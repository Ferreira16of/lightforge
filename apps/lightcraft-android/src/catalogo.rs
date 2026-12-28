//! Catálogo do Lightforge alimentado pela biblioteca copy-in.
//!
//! A cópia por hash ([`crate::biblioteca`]) guarda o arquivo no sandbox;
//! quem mostra a foto na grade original e abre no editor original é o
//! catálogo do engine. Este módulo é a ponte entre os dois:
//!
//! - a biblioteca do engine mora em `biblioteca/catalogo/` dentro do
//!   sandbox (persistente: grade, flags, edições e álbuns sobrevivem ao
//!   fechar o app; nada de foto demo/procedural — `seed_demo` desligado);
//! - foto copiada entra com `library.import` em modo **add** (referencia o
//!   arquivo onde ele já está, em `originais/`; nenhuma segunda cópia);
//! - a leitura dos arquivos (probe, hash, metadados) roda em thread
//!   separada com o mesmo `ImportJob` da UI desktop, e o commit no
//!   catálogo acontece na thread da janela, em lotes — importar 50 fotos
//!   não congela a tela;
//! - na abertura, [`crate::biblioteca::listar_originais`] reconcilia:
//!   foto copiada antes de o catálogo existir, restaurada de backup ou com
//!   o processo morto entre a cópia e o registro entra na grade sozinha.
//!   O engine deduplica por caminho/conteúdo, então reconciliar de novo
//!   não duplica foto nenhuma.
//!
//! Erro aqui nunca some: vira texto pt-BR acionável para o cartão do host.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use lightcraft_engine::Session;
use lightcraft_engine::import::{ImportCleanup, ImportJob, ImportOptions, Prepared};

/// Pasta da biblioteca do engine dentro da biblioteca copy-in.
pub fn dir_catalogo(dir_biblioteca: &Path) -> PathBuf {
    dir_biblioteca.join("catalogo")
}

/// Abre (ou cria) a biblioteca persistente do engine no sandbox.
/// Devolve quantas fotos o catálogo já tinha. Erro = texto pt-BR com o
/// próximo passo; o host mostra e segue sem persistência em vez de fingir
/// que salvou.
pub fn abrir_biblioteca(session: &mut Session, dir_biblioteca: &Path) -> Result<usize, String> {
    let dir = dir_catalogo(dir_biblioteca);
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Não consegui criar a pasta da biblioteca ({e}). \
             Confira o espaço livre do aparelho e abra o Lightforge de novo."
        )
    })?;
    session.open_library(&dir, false).map_err(|e| {
        format!(
            "Não consegui abrir sua biblioteca ({e}). \
             Feche o Lightforge e abra de novo; se continuar, restaure um backup em Configurações."
        )
    })?;
    Ok(session.catalog.len())
}

/// O que uma leva de importação fez no catálogo, para a tela contar a
/// verdade (nada de sucesso falso: falha entra com nome e motivo).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ResumoCatalogo {
    /// Fotos novas que entraram na grade.
    pub importadas: usize,
    /// Fotos que voltaram de "Excluídas recentemente" com as edições.
    pub restauradas: usize,
    /// Já estavam no catálogo (continuam na grade, sem duplicar).
    pub duplicadas: usize,
    /// (caminho, motivo do engine) de quem não entrou.
    pub falhas: Vec<(String, String)>,
    /// Primeira foto que entrou/voltou (a que fica selecionada na grade).
    pub primeira: Option<u64>,
    /// Ids que entraram/voltaram, na ordem (fechar a leva e selecionar).
    pub ids: Vec<u64>,
}

impl ResumoCatalogo {
    fn absorver(&mut self, valor: &serde_json::Value) {
        let lista = |chave: &str| valor[chave].as_array().cloned().unwrap_or_default();
        let importadas = lista("imported");
        let restauradas = lista("restored");
        for id in importadas.iter().chain(&restauradas).filter_map(serde_json::Value::as_u64) {
            if self.primeira.is_none() {
                self.primeira = Some(id);
            }
            self.ids.push(id);
        }
        self.importadas += importadas.len();
        self.restauradas += restauradas.len();
        self.duplicadas += lista("duplicates").len();
        for falha in lista("failed") {
            let caminho = falha[0].as_str().unwrap_or_default().to_string();
            let motivo = falha[1].as_str().unwrap_or_default().to_string();
            self.falhas.push((caminho, motivo));
        }
    }

    /// Texto pt-BR para o cartão do host. `None` quando não há nada a
    /// dizer (reconciliação da abertura sem foto nova nem falha: abrir o
    /// app não pode cuspir mensagem à toa).
    pub fn mensagem(&self, silencioso_se_nada_novo: bool) -> Option<String> {
        let novas = self.importadas + self.restauradas;
        if novas == 0 && self.falhas.is_empty() {
            if silencioso_se_nada_novo || self.duplicadas == 0 {
                return None;
            }
            return Some(if self.duplicadas == 1 {
                "Essa foto já estava na biblioteca e continua na grade.".to_string()
            } else {
                format!("Essas {} fotos já estavam na biblioteca e continuam na grade.", self.duplicadas)
            });
        }
        let mut partes = Vec::new();
        if novas > 0 {
            partes.push(if novas == 1 {
                "1 foto entrou na biblioteca e já está na grade".to_string()
            } else {
                format!("{novas} fotos entraram na biblioteca e já estão na grade")
            });
        }
        if self.duplicadas > 0 {
            partes.push(format!(
                "{} já {} na biblioteca",
                self.duplicadas,
                if self.duplicadas == 1 { "estava" } else { "estavam" }
            ));
        }
        if !self.falhas.is_empty() {
            partes.push(format!(
                "{} não {} entrar no catálogo",
                self.falhas.len(),
                if self.falhas.len() == 1 { "conseguiu" } else { "conseguiram" }
            ));
        }
        let mut texto = partes.join(", ") + ".";
        for (caminho, motivo) in &self.falhas {
            let nome = Path::new(caminho)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| caminho.clone());
            texto.push_str(&format!(
                " {nome}: {motivo}. Toque em Importar de novo; se continuar, confira se o arquivo abre na galeria."
            ));
        }
        Some(texto)
    }
}

/// Importação em andamento: worker lendo arquivos, host commitando lotes.
/// Uma por vez; leva nova espera na fila do host (o `ImportJob` deduplica
/// contra o catálogo no commit, então ordem não duplica foto).
pub struct ImportacaoCatalogo {
    lotes: Receiver<Prepared>,
    cancelar: std::sync::Arc<AtomicBool>,
    opts: ImportOptions,
    agora: String,
    limpeza: ImportCleanup,
    commit_inicial: u64,
    resumo: ResumoCatalogo,
    /// Reconciliação da abertura: sem foto nova, sem mensagem.
    pub silencioso_se_nada_novo: bool,
}

impl Drop for ImportacaoCatalogo {
    fn drop(&mut self) {
        // App fechando / leva substituída: o worker para no próximo arquivo.
        // O que já commitou fica; o resto reconcilia na próxima abertura.
        self.cancelar.store(true, Ordering::Relaxed);
    }
}

impl ImportacaoCatalogo {
    /// Começa a importar `caminhos` (arquivos já no sandbox) para o
    /// catálogo. `acordar` é chamado pelo worker a cada lote pronto (o
    /// host passa `ctx.request_repaint`); sem ele, o poll do host a cada
    /// frame também drena.
    pub fn comecar(
        session: &mut Session,
        caminhos: Vec<PathBuf>,
        silencioso_se_nada_novo: bool,
        acordar: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        // Add: o arquivo já mora no sandbox (copy-in); o catálogo só
        // referencia. Copy aqui duplicaria cada foto dentro do aparelho.
        let opts = ImportOptions::default();
        let mut job = ImportJob::new(session, opts.clone()).map_err(|e| {
            format!(
                "Não consegui preparar a importação ({e}). \
                 Toque em Importar de novo; se continuar, feche e abra o Lightforge."
            )
        })?;
        let agora = job.now().to_string();
        let cancelar = std::sync::Arc::new(AtomicBool::new(false));
        let cancelar_worker = cancelar.clone();
        // Canal limitado: o worker espera enquanto a janela commita, então
        // os arquivos lidos em memória ficam em poucos lotes.
        let (tx, rx) = std::sync::mpsc::sync_channel::<Prepared>(4);
        let arquivos: Vec<String> =
            caminhos.iter().map(|c| c.to_string_lossy().into_owned()).collect();
        std::thread::Builder::new()
            .name("lightforge-catalogo".into())
            .spawn(move || {
                let expandidos = job.expand(&arquivos);
                for lote in expandidos.chunks(lightcraft_engine::import::batch_size()) {
                    if cancelar_worker.load(Ordering::Relaxed) {
                        break;
                    }
                    let preparado = match lightcraft_engine::guard::catch("import", || {
                        job.prepare_files(lote.to_vec(), &cancelar_worker)
                    }) {
                        Ok(preparado) => preparado,
                        Err(_) => break, // registrado no log; o que já leu entra
                    };
                    if tx.send(preparado).is_err() {
                        break; // host desistiu: nada mais commita
                    }
                    acordar();
                }
                acordar();
            })
            .map_err(|e| {
                format!(
                    "Não consegui começar a importação ({e}). \
                     Feche o Lightforge e abra de novo."
                )
            })?;
        Ok(Self {
            lotes: rx,
            cancelar,
            opts,
            agora,
            limpeza: ImportCleanup::default(),
            commit_inicial: session.commits(),
            resumo: ResumoCatalogo::default(),
            silencioso_se_nada_novo,
        })
    }

    /// Commita os lotes prontos (chamar a cada frame na thread da janela).
    /// `Some(resumo)` uma única vez, quando o worker terminou e tudo que
    /// ele leu já está no catálogo — é aí que a grade mostra as fotos e a
    /// primeira fica selecionada, pronta para abrir no editor.
    pub fn avancar(&mut self, session: &mut Session) -> Option<ResumoCatalogo> {
        loop {
            match self.lotes.try_recv() {
                Ok(preparado) => {
                    let opts = &self.opts;
                    let agora = self.agora.clone();
                    let limpeza = &mut self.limpeza;
                    let resultado = session.execute_fn("library.import", |s| {
                        let relatorio = lightcraft_engine::import::commit_batch(
                            s, opts, &agora, preparado, limpeza,
                        )?;
                        lightcraft_engine::cmd::library::import_batch_done(
                            s, relatorio, None, None,
                        )
                    });
                    match resultado {
                        Ok(valor) => self.resumo.absorver(&valor),
                        Err(e) => self.resumo.falhas.push((
                            "lote de fotos".to_string(),
                            e.to_string(),
                        )),
                    }
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    // Fecha a leva como o comando faz: um passo de desfazer
                    // só ("Add N Photos") e a primeira foto selecionada.
                    let relatorio = serde_json::json!({
                        "imported": self.resumo.ids,
                        "restored": [],
                    });
                    if self.resumo.importadas + self.resumo.restauradas > 0 {
                        let _ = lightcraft_engine::cmd::library::import_finished(
                            session,
                            self.commit_inicial,
                            relatorio,
                        );
                    }
                    // Cópias redundantes que o commit apontou (modo add no
                    // sandbox normalmente não gera nenhuma): remove fora
                    // da janela, como o desktop faz.
                    if let Some(trabalho) = std::mem::take(&mut self.limpeza).job(session) {
                        std::thread::spawn(move || {
                            for (caminho, motivo) in trabalho() {
                                log::warn!(
                                    "Limpeza do import não removeu {caminho}: {motivo}"
                                );
                            }
                        });
                    }
                    return Some(std::mem::take(&mut self.resumo));
                }
            }
        }
    }
}

/// Importação síncrona (testes e caminhos sem janela): mesma rota do
/// worker, sem thread. Não usar na UI com muitas fotos.
pub fn importar_agora(
    session: &mut Session,
    caminhos: &[PathBuf],
) -> Result<ResumoCatalogo, String> {
    let arquivos: Vec<String> =
        caminhos.iter().map(|c| c.to_string_lossy().into_owned()).collect();
    let valor = session
        .execute(
            "library.import",
            &serde_json::json!({ "paths": arquivos, "mode": "add" }),
        )
        .map_err(|e| {
            format!(
                "Não consegui colocar as fotos no catálogo ({e}). \
                 Toque em Importar de novo; se continuar, feche e abra o Lightforge."
            )
        })?;
    let mut resumo = ResumoCatalogo::default();
    resumo.absorver(&valor);
    Ok(resumo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biblioteca::{
        RelatorioImportacao, analisar_uri, importar_arquivo_temporario, importar_leitor,
        listar_originais, nome_temporario_unico,
    };
    use std::io::Cursor;

    /// PNG real 24×16 (decodificável pelo engine), duas cores = dois hashes.
    const PNG_A: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 24, 0, 0, 0, 16,
        8, 2, 0, 0, 0, 131, 70, 40, 194, 0, 0, 0, 26, 73, 68, 65, 84, 120, 156, 99, 56, 17, 160,
        65, 21, 196, 48, 106, 208, 168, 65, 163, 6, 141, 26, 68, 25, 2, 0, 52, 200, 224, 16, 245,
        206, 24, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    const PNG_B: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 24, 0, 0, 0, 16,
        8, 2, 0, 0, 0, 131, 70, 40, 194, 0, 0, 0, 26, 73, 68, 65, 84, 120, 156, 99, 208, 136, 58,
        65, 21, 196, 48, 106, 208, 168, 65, 163, 6, 141, 26, 68, 25, 2, 0, 142, 168, 239, 16, 180,
        92, 203, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    fn dir_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("lightforge-catalogo-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sessao() -> Session {
        Session::new().with_fs().with_system_clock()
    }

    #[test]
    fn foto_copiada_entra_na_grade_e_persiste() {
        let dir = dir_teste("grade");
        // Copy-in primeiro (como a ponte faz), catálogo depois.
        let a = importar_leitor(&dir, "IMG_1.png", Some("image/png"), Cursor::new(PNG_A)).unwrap();
        let b = importar_leitor(&dir, "IMG_2.png", Some("image/png"), Cursor::new(PNG_B)).unwrap();

        let mut s = sessao();
        assert_eq!(abrir_biblioteca(&mut s, &dir).unwrap(), 0, "biblioteca nova, sem demo");
        let resumo = importar_agora(&mut s, &[a.caminho.clone(), b.caminho.clone()]).unwrap();
        assert_eq!(resumo.importadas, 2, "{resumo:?}");
        assert!(resumo.falhas.is_empty(), "{resumo:?}");
        // Grade original: as duas visíveis, primeira selecionada p/ o editor.
        assert_eq!(s.visible().len(), 2);
        assert!(s.active().is_some());
        assert!(resumo.mensagem(false).unwrap().contains("na grade"));

        // Reimportar/reconciliar não duplica.
        let de_novo = importar_agora(&mut s, &listar_originais(&dir)).unwrap();
        assert_eq!(de_novo.importadas, 0, "{de_novo:?}");
        assert_eq!(de_novo.duplicadas, 2, "{de_novo:?}");
        assert_eq!(s.visible().len(), 2);
        assert!(de_novo.mensagem(true).is_none(), "reconciliação quieta sem novidade");
        drop(s);

        // Fechar e abrir: catálogo persistiu no sandbox, fotos na grade.
        let mut s2 = sessao();
        assert_eq!(abrir_biblioteca(&mut s2, &dir).unwrap(), 2);
        assert_eq!(s2.visible().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cadeia inteira do picker, sem aparelho: URIs do seletor ->
    /// `copiarUri` do Java simulado (bytes num tmp `chegada-*.part` +
    /// nome/mime) -> copy-in por hash -> relatório -> catálogo/grade.
    /// É o caminho que a v7 quebrou na fronteira JNI (o retorno do
    /// picker nunca entrava no Rust); aqui fica provado que, entrando,
    /// a foto aparece na grade — e escolher a mesma de novo não duplica.
    #[test]
    fn picker_copy_in_e_grade_ponta_a_ponta() {
        let dir = dir_teste("picker-grade");
        // O que o Java entrega ao nativeSeletorResultado: URIs content://.
        let escolhidas = [
            ("content://media/external/images/media/101", "IMG_101.png", PNG_A),
            ("content://media/external/images/media/102", "IMG_102.png", PNG_B),
        ];
        let mut relatorio = RelatorioImportacao::default();
        for (uri, nome, bytes) in escolhidas {
            // Espelho de importar_uma (ponte_android.rs) sem o JNI.
            analisar_uri(uri).unwrap();
            let tmp = dir.join("tmp").join(nome_temporario_unico("chegada", "part"));
            std::fs::create_dir_all(tmp.parent().unwrap()).unwrap();
            std::fs::write(&tmp, bytes).unwrap(); // copiarUri "ok"
            relatorio.registrar(importar_arquivo_temporario(
                &dir,
                &tmp,
                nome,
                Some("image/png"),
            ));
            assert!(!tmp.exists(), "tmp do picker foi movido, não copiado");
        }
        assert_eq!(relatorio.importadas.len(), 2, "{}", relatorio.resumo());
        assert!(relatorio.falhas.is_empty(), "{}", relatorio.resumo());
        assert!(
            relatorio.resumo().contains("2 fotos importadas"),
            "{}",
            relatorio.resumo()
        );

        // FotosCopiadas -> host -> catálogo: as duas na grade.
        let mut s = sessao();
        assert_eq!(abrir_biblioteca(&mut s, &dir).unwrap(), 0);
        let caminhos: Vec<PathBuf> =
            relatorio.importadas.iter().map(|f| f.caminho.clone()).collect();
        let resumo = importar_agora(&mut s, &caminhos).unwrap();
        assert_eq!(resumo.importadas, 2, "{resumo:?}");
        assert_eq!(s.visible().len(), 2, "picker -> grade: as duas visíveis");

        // Escolher a mesma foto no picker de novo: duplicada no copy-in,
        // grade continua com 2 (nenhuma cópia nem entrada nova).
        let tmp = dir.join("tmp").join(nome_temporario_unico("chegada", "part"));
        std::fs::write(&tmp, PNG_A).unwrap();
        let de_novo =
            importar_arquivo_temporario(&dir, &tmp, "IMG_101.png", Some("image/png")).unwrap();
        assert!(de_novo.duplicada);
        let resumo = importar_agora(&mut s, &[de_novo.caminho]).unwrap();
        assert_eq!(resumo.importadas, 0, "{resumo:?}");
        assert_eq!(s.visible().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_importa_e_seleciona_primeira() {
        let dir = dir_teste("worker");
        let a = importar_leitor(&dir, "IMG_1.png", None, Cursor::new(PNG_A)).unwrap();
        let mut s = sessao();
        abrir_biblioteca(&mut s, &dir).unwrap();
        let mut importacao =
            ImportacaoCatalogo::comecar(&mut s, vec![a.caminho], false, || {}).unwrap();
        let resumo = loop {
            if let Some(resumo) = importacao.avancar(&mut s) {
                break resumo;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(resumo.importadas, 1, "{resumo:?}");
        assert_eq!(s.visible().len(), 1);
        assert_eq!(s.active().map(|id| id.0), resumo.primeira);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arquivo_quebrado_vira_falha_nomeada_nao_sucesso() {
        let dir = dir_teste("quebrado");
        let foto =
            importar_leitor(&dir, "quebrada.jpg", None, Cursor::new(b"nao-e-jpeg")).unwrap();
        let mut s = sessao();
        abrir_biblioteca(&mut s, &dir).unwrap();
        let resumo = importar_agora(&mut s, &[foto.caminho]).unwrap();
        assert_eq!(resumo.importadas, 0, "{resumo:?}");
        assert_eq!(resumo.falhas.len(), 1, "{resumo:?}");
        let mensagem = resumo.mensagem(false).unwrap();
        assert!(mensagem.contains("não conseguiu entrar"), "{mensagem}");
        assert!(mensagem.contains("Importar de novo"), "{mensagem}");
        assert_eq!(s.visible().len(), 0, "quebrada não finge estar na grade");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
