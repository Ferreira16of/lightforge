//! Fila de exportação retomável, backup da biblioteca em arquivo único e
//! preset com marca d'água embutida (decisões Anthony, 2026-12-27).
//!
//! - **Fila persistente**: cada export/share vira um trabalho gravado em
//!   `fila-exportacao.json` no sandbox (escrita atômica a cada transição).
//!   Processo morto no meio não perde nem duplica: trabalho `em_andamento`
//!   volta a `pendente` na próxima abertura e a fila retoma de onde parou.
//!   Falha fica registrada com mensagem pt-BR — nunca some em silêncio.
//! - **Backup único** (`.lfbak`): originais + presets + fila num arquivo só,
//!   com SHA-256 por entrada. Restaurar confere hash, recusa caminho fora da
//!   biblioteca (travessia) e deduplica o que já existe.
//! - **Marca d'água dentro do preset**: a imagem vai embutida em base64 no
//!   JSON do preset — nunca caminho de arquivo, que quebra ao trocar de
//!   aparelho ou apagar a foto da galeria.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::biblioteca::{
    ErroBiblioteca, OpcoesCompartilhamento, nome_temporario_unico, sincronizar_diretorio,
};

// ---------------------------------------------------------------- fila ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestinoExportacao {
    Galeria,
    Compartilhar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoTrabalho {
    Pendente,
    EmAndamento,
    /// Galeria em Android antigo esperando o usuário permitir (retomável:
    /// não é falha; a permissão concedida retoma pela fila).
    AguardandoPermissao,
    Feito,
    Falhou,
}

/// Trava única da fila/backup neste processo: um worker por vez. Quem
/// carrega-altera-salva (ponte) segura a trava o ciclo inteiro — sem isto
/// dois toques simultâneos se sobrescreviam e trabalho sumia/duplicava.
static TRAVA_FILA: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn com_fila_exclusiva<T>(f: impl FnOnce() -> T) -> T {
    let _trava = TRAVA_FILA.lock().unwrap_or_else(|e| e.into_inner());
    f()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrabalhoExportacao {
    pub id: u64,
    pub destino: DestinoExportacao,
    /// Caminho da foto no sandbox (originais/<hash>.<ext>).
    pub caminho: String,
    pub nome_original: String,
    pub estado: EstadoTrabalho,
    pub tentativas: u32,
    /// Última falha em pt-BR acionável, se houve.
    pub ultimo_erro: Option<String>,
}

/// Fila persistente em `biblioteca/fila-exportacao.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FilaExportacao {
    pub trabalhos: Vec<TrabalhoExportacao>,
    proximo_id: u64,
}

fn caminho_fila(dir_biblioteca: &Path) -> PathBuf {
    dir_biblioteca.join("fila-exportacao.json")
}

fn gravar_atomico(caminho: &Path, bytes: &[u8]) -> Result<(), ErroBiblioteca> {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai).map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
    }
    let pai = caminho.parent().unwrap_or(Path::new("."));
    let tmp = pai.join(nome_temporario_unico("gravacao", "part"));
    let resultado = (|| -> Result<(), ErroBiblioteca> {
        let mut arquivo = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        arquivo.write_all(bytes).map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        arquivo.sync_all().map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        drop(arquivo);
        std::fs::rename(&tmp, caminho).map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        sincronizar_diretorio(pai).map_err(|e| ErroBiblioteca::Io(e.to_string()))
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultado
}

impl FilaExportacao {
    /// Carrega a fila; trabalho que estava `em_andamento` quando o processo
    /// morreu volta a `pendente` (retomável). Arquivo ausente = fila vazia;
    /// arquivo corrompido = erro acionável, nunca fila zerada em silêncio.
    pub fn carregar(dir_biblioteca: &Path) -> Result<Self, ErroBiblioteca> {
        let caminho = caminho_fila(dir_biblioteca);
        let texto = match std::fs::read_to_string(&caminho) {
            Ok(texto) => texto,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(ErroBiblioteca::Io(e.to_string())),
        };
        let mut fila: Self = match serde_json::from_str(&texto) {
            Ok(fila) => fila,
            Err(e) => {
                // Quarentena: o arquivo corrompido é preservado com nome
                // próprio e o usuário fica sabendo — nunca zerado em silêncio
                // nem sobrescrito pela próxima gravação.
                let quarentena = dir_biblioteca
                    .join(nome_temporario_unico("fila-exportacao.corrompida", "json"));
                let _ = std::fs::rename(&caminho, &quarentena);
                if let Some(pai) = caminho.parent() {
                    let _ = sincronizar_diretorio(pai);
                }
                return Err(ErroBiblioteca::Io(format!(
                    "fila de exportação corrompida ({e}) foi isolada em {}; exporte de novo",
                    quarentena.display()
                )));
            }
        };
        // IDs duplicados / proximo_id atrasado = fila adulterada/corrompida.
        let mut ids: Vec<u64> = fila.trabalhos.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1])
            || ids.last().is_some_and(|maior| fila.proximo_id < *maior)
        {
            let quarentena = dir_biblioteca
                .join(nome_temporario_unico("fila-exportacao.corrompida", "json"));
            let _ = std::fs::rename(&caminho, &quarentena);
            return Err(ErroBiblioteca::Io(
                "fila de exportação com IDs inconsistentes foi isolada; exporte de novo".into(),
            ));
        }
        for trabalho in &mut fila.trabalhos {
            if trabalho.estado == EstadoTrabalho::EmAndamento {
                trabalho.estado = EstadoTrabalho::Pendente;
            }
        }
        Ok(fila)
    }

    pub fn salvar(&self, dir_biblioteca: &Path) -> Result<(), ErroBiblioteca> {
        let texto = serde_json::to_string_pretty(self)
            .map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        gravar_atomico(&caminho_fila(dir_biblioteca), texto.as_bytes())
    }

    /// Enfileira (deduplicando pendente igual) e já persiste: se o processo
    /// morrer logo depois do toque, o trabalho existe na próxima abertura.
    pub fn enfileirar(
        &mut self,
        dir_biblioteca: &Path,
        destino: DestinoExportacao,
        caminho: &Path,
        nome_original: &str,
    ) -> Result<u64, ErroBiblioteca> {
        let caminho_texto = caminho.to_string_lossy().into_owned();
        if let Some(existente) = self.trabalhos.iter().find(|t| {
            t.destino == destino
                && t.caminho == caminho_texto
                && matches!(
                t.estado,
                EstadoTrabalho::Pendente
                    | EstadoTrabalho::EmAndamento
                    | EstadoTrabalho::AguardandoPermissao
            )
        }) {
            return Ok(existente.id);
        }
        self.proximo_id += 1;
        let id = self.proximo_id;
        self.trabalhos.push(TrabalhoExportacao {
            id,
            destino,
            caminho: caminho_texto,
            nome_original: nome_original.to_string(),
            estado: EstadoTrabalho::Pendente,
            tentativas: 0,
            ultimo_erro: None,
        });
        self.salvar(dir_biblioteca)?;
        Ok(id)
    }

    pub fn pendentes(&self) -> usize {
        self.trabalhos
            .iter()
            .filter(|t| t.estado == EstadoTrabalho::Pendente)
            .count()
    }

    /// Processa os pendentes em ordem, persistindo cada transição
    /// (checkpoint por trabalho). `executar` faz o trabalho de verdade
    /// (MediaStore/share via ponte) e devolve a mensagem de sucesso.
    /// Falha não trava a fila: fica registrada e o próximo roda.
    pub fn processar<F>(
        &mut self,
        dir_biblioteca: &Path,
        executar: F,
    ) -> Result<Vec<String>, ErroBiblioteca>
    where
        F: FnMut(&TrabalhoExportacao) -> Result<String, ErroBiblioteca>,
    {
        self.processar_interno(dir_biblioteca, None, true, executar)
    }

    /// Só um destino (retomada automática na abertura: só galeria —
    /// compartilhar nunca reabre o chooser sozinho).
    pub fn processar_destino<F>(
        &mut self,
        dir_biblioteca: &Path,
        destino: DestinoExportacao,
        executar: F,
    ) -> Result<Vec<String>, ErroBiblioteca>
    where
        F: FnMut(&TrabalhoExportacao) -> Result<String, ErroBiblioteca>,
    {
        self.processar_interno(dir_biblioteca, Some(destino), false, executar)
    }

    fn processar_interno<F>(
        &mut self,
        dir_biblioteca: &Path,
        destino: Option<DestinoExportacao>,
        incluir_aguardando: bool,
        mut executar: F,
    ) -> Result<Vec<String>, ErroBiblioteca>
    where
        F: FnMut(&TrabalhoExportacao) -> Result<String, ErroBiblioteca>,
    {
        let mut mensagens = Vec::new();
        let ids: Vec<u64> = self
            .trabalhos
            .iter()
            .filter(|t| {
                destino.is_none_or(|d| t.destino == d)
                    && (t.estado == EstadoTrabalho::Pendente
                        || (incluir_aguardando
                            && t.estado == EstadoTrabalho::AguardandoPermissao))
            })
            .map(|t| t.id)
            .collect();
        for id in ids {
            let Some(trabalho) = self.trabalhos.iter_mut().find(|t| t.id == id) else {
                continue;
            };
            trabalho.estado = EstadoTrabalho::EmAndamento;
            trabalho.tentativas += 1;
            let copia = trabalho.clone();
            self.salvar(dir_biblioteca)?;
            let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                executar(&copia)
            }))
            .unwrap_or_else(|_| {
                Err(ErroBiblioteca::Io(
                    "exportação interrompida por erro interno".into(),
                ))
            });
            let Some(trabalho) = self.trabalhos.iter_mut().find(|t| t.id == id) else {
                continue;
            };
            match resultado {
                Ok(mensagem) => {
                    trabalho.estado = EstadoTrabalho::Feito;
                    trabalho.ultimo_erro = None;
                    mensagens.push(mensagem);
                }
                Err(erro @ ErroBiblioteca::AguardandoPermissaoGaleria(_)) => {
                    // Retomável: fica aguardando a permissão, não é falha.
                    trabalho.estado = EstadoTrabalho::AguardandoPermissao;
                    trabalho.ultimo_erro = Some(erro.texto());
                    mensagens.push(erro.texto());
                }
                Err(erro) => {
                    trabalho.estado = EstadoTrabalho::Falhou;
                    trabalho.ultimo_erro = Some(erro.texto());
                    mensagens.push(erro.texto());
                }
            }
            self.salvar(dir_biblioteca)?;
        }
        // Feitos antigos saem da fila para ela não crescer para sempre;
        // falhos ficam até o usuário ver (nunca somem em silêncio).
        self.trabalhos.retain(|t| t.estado != EstadoTrabalho::Feito);
        self.salvar(dir_biblioteca)?;
        Ok(mensagens)
    }
}

impl FilaExportacao {
    /// Compartilhamentos pendentes não retomam sozinhos na abertura (o
    /// chooser não pode pipocar sem toque): viram falha visível.
    pub fn cancelar_compartilhamentos_pendentes(
        &mut self,
        dir_biblioteca: &Path,
    ) -> Result<usize, ErroBiblioteca> {
        let mut n = 0;
        for t in &mut self.trabalhos {
            if t.destino == DestinoExportacao::Compartilhar
                && matches!(
                    t.estado,
                    EstadoTrabalho::Pendente
                        | EstadoTrabalho::EmAndamento
                        | EstadoTrabalho::AguardandoPermissao
                )
            {
                t.estado = EstadoTrabalho::Falhou;
                t.ultimo_erro = Some(
                    "Compartilhamento não foi retomado sozinho. Toque em Compartilhar de novo."
                        .into(),
                );
                n += 1;
            }
        }
        if n > 0 {
            self.salvar(dir_biblioteca)?;
        }
        Ok(n)
    }

    /// v18: todo trabalho pendente da fila antiga é cancelado. A fila
    /// guardava só o caminho do ORIGINAL; retomar exportaria a foto sem
    /// os ajustes, fingindo ser a editada. Exportar de novo passa pelo
    /// formulário novo (engine renderiza com ajustes). Falha visível,
    /// nunca some em silêncio.
    pub fn cancelar_todos_pendentes(
        &mut self,
        dir_biblioteca: &Path,
    ) -> Result<usize, ErroBiblioteca> {
        let mut n = 0;
        for t in &mut self.trabalhos {
            if matches!(
                t.estado,
                EstadoTrabalho::Pendente
                    | EstadoTrabalho::EmAndamento
                    | EstadoTrabalho::AguardandoPermissao
            ) {
                t.estado = EstadoTrabalho::Falhou;
                t.ultimo_erro = Some(
                    "Exportação antiga cancelada: ela sairia sem seus ajustes. Exporte de novo pelo botão Exportar."
                        .into(),
                );
                n += 1;
            }
        }
        if n > 0 {
            self.salvar(dir_biblioteca)?;
        }
        Ok(n)
    }

    /// Permissão negada: quem aguardava vira falha visível (não some).
    pub fn falhar_aguardando_permissao(
        &mut self,
        dir_biblioteca: &Path,
    ) -> Result<Vec<String>, ErroBiblioteca> {
        let mut mensagens = Vec::new();
        for t in &mut self.trabalhos {
            if t.estado == EstadoTrabalho::AguardandoPermissao {
                let erro = ErroBiblioteca::LeituraNegada(t.nome_original.clone());
                t.estado = EstadoTrabalho::Falhou;
                t.ultimo_erro = Some(erro.texto());
                mensagens.push(erro.texto());
            }
        }
        if !mensagens.is_empty() {
            self.salvar(dir_biblioteca)?;
        }
        Ok(mensagens)
    }
}

// -------------------------------------------------------------- backup ---

const MAGIA_BACKUP: &[u8] = b"LFBK1\n";
pub const EXTENSAO_BACKUP: &str = "lfbak";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RelatorioBackup {
    pub arquivos: usize,
    pub bytes: u64,
    pub ja_existiam: usize,
}

impl RelatorioBackup {
    pub fn resumo(&self, acao: &str) -> String {
        format!(
            "Backup {acao}: {} arquivo(s), {} já existiam na biblioteca.",
            self.arquivos, self.ja_existiam
        )
    }
}

/// Limites do restore (backup hostil não enche o aparelho nem a RAM).
pub const LIMITE_ENTRADAS_BACKUP: usize = 100_000;
pub const LIMITE_BYTES_ENTRADA_BACKUP: u64 = 16 * 1024 * 1024 * 1024;
pub const LIMITE_BYTES_TOTAL_BACKUP: u64 = 64 * 1024 * 1024 * 1024;

/// Espaço livre no volume de `dir` (statvfs no Unix/Android).
pub fn espaco_livre_bytes(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let caminho = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        // SAFETY: statvfs com buffer válido e caminho NUL-terminado.
        unsafe {
            let mut stat: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(caminho.as_ptr(), &mut stat) != 0 {
                return None;
            }
            Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

fn coletar_arquivos(dir_biblioteca: &Path) -> Result<Vec<PathBuf>, ErroBiblioteca> {
    // Qualquer falha de leitura aborta: backup incompleto nunca anuncia
    // sucesso. Só `NotFound` de originais/presets (biblioteca nova) é vazio.
    let mut saida = Vec::new();
    let mut pilha = vec![
        dir_biblioteca.join("originais"),
        dir_biblioteca.join("presets"),
    ];
    let fila = caminho_fila(dir_biblioteca);
    match std::fs::symlink_metadata(&fila) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(ErroBiblioteca::Io("fila é link simbólico; backup recusado".into()));
        }
        Ok(meta) if meta.is_file() => saida.push(fila),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_erro(e)),
    }
    while let Some(dir) = pilha.pop() {
        let entradas = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io_erro(e)),
        };
        for entrada in entradas {
            let entrada = entrada.map_err(io_erro)?;
            let caminho = entrada.path();
            let meta = std::fs::symlink_metadata(&caminho).map_err(io_erro)?;
            if meta.file_type().is_symlink() {
                return Err(ErroBiblioteca::Io(format!(
                    "link simbólico na biblioteca não entra no backup: {}",
                    caminho.display()
                )));
            }
            if meta.is_dir() {
                pilha.push(caminho);
            } else if meta.is_file() {
                saida.push(caminho);
            }
        }
    }
    saida.sort();
    Ok(saida)
}

fn hash_streaming(arquivo: &Path) -> Result<([u8; 32], u64), ErroBiblioteca> {
    let mut entrada = File::open(arquivo).map_err(io_erro)?;
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = entrada.read(&mut buf).map_err(io_erro)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        bytes += n as u64;
    }
    Ok((hasher.finalize().into(), bytes))
}

/// Exporta a biblioteca inteira (originais + presets + fila) para um único
/// arquivo `.lfbak`, com SHA-256 por entrada. **Streaming** (RAW nunca
/// inteiro na RAM), temporário único e o destino só é substituído depois
/// do sucesso completo (fsync arquivo + diretório).
pub fn exportar_backup(
    dir_biblioteca: &Path,
    destino: &Path,
) -> Result<RelatorioBackup, ErroBiblioteca> {
    let arquivos = coletar_arquivos(dir_biblioteca)?;
    if arquivos.is_empty() {
        return Err(ErroBiblioteca::SemFoto);
    }
    let pai = destino.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(pai).map_err(io_erro)?;
    let tmp = pai.join(nome_temporario_unico("backup", "part"));
    let resultado = exportar_backup_para(&arquivos, dir_biblioteca, &tmp);
    match resultado {
        Ok(relatorio) => {
            std::fs::rename(&tmp, destino).map_err(io_erro)?;
            sincronizar_diretorio(pai).map_err(io_erro)?;
            Ok(relatorio)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn exportar_backup_para(
    arquivos: &[PathBuf],
    dir_biblioteca: &Path,
    tmp: &Path,
) -> Result<RelatorioBackup, ErroBiblioteca> {
    let mut saida = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(io_erro)?;
    saida.write_all(MAGIA_BACKUP).map_err(io_erro)?;
    let mut relatorio = RelatorioBackup::default();
    let mut buf = [0u8; 64 * 1024];
    for arquivo in arquivos {
        let relativo = arquivo
            .strip_prefix(dir_biblioteca)
            .map_err(|_| ErroBiblioteca::Io("arquivo fora da biblioteca".into()))?
            .to_string_lossy()
            .replace('\\', "/");
        // Passada 1: hash + tamanho em streaming.
        let (hash, tamanho) = hash_streaming(arquivo)?;
        saida.write_all(&(relativo.len() as u32).to_le_bytes()).map_err(io_erro)?;
        saida.write_all(relativo.as_bytes()).map_err(io_erro)?;
        saida.write_all(&tamanho.to_le_bytes()).map_err(io_erro)?;
        saida.write_all(&hash).map_err(io_erro)?;
        // Passada 2: copia em streaming conferindo que não mudou no meio.
        let mut entrada = File::open(arquivo).map_err(io_erro)?;
        let mut hasher = Sha256::new();
        let mut copiados = 0u64;
        loop {
            let n = entrada.read(&mut buf).map_err(io_erro)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            saida.write_all(&buf[..n]).map_err(io_erro)?;
            copiados += n as u64;
        }
        if copiados != tamanho || hasher.finalize().as_slice() != hash {
            return Err(ErroBiblioteca::Io(format!(
                "“{relativo}” mudou durante o backup; tente de novo"
            )));
        }
        relatorio.arquivos += 1;
        relatorio.bytes += tamanho;
    }
    saida.write_all(&0u32.to_le_bytes()).map_err(io_erro)?;
    saida.sync_all().map_err(io_erro)?;
    Ok(relatorio)
}

/// Restaura um `.lfbak`: streaming com limites, staging (nada entra na
/// biblioteca até o backup inteiro conferir), espaço livre conferido,
/// hash do destino conferido no dedup e conflito nunca sobrescreve.
pub fn importar_backup(
    dir_biblioteca: &Path,
    origem: &Path,
) -> Result<RelatorioBackup, ErroBiblioteca> {
    std::fs::create_dir_all(dir_biblioteca).map_err(io_erro)?;
    let staging = dir_biblioteca
        .join("tmp")
        .join(nome_temporario_unico("restauracao", ""));
    std::fs::create_dir_all(&staging).map_err(io_erro)?;
    let resultado = importar_backup_staging(dir_biblioteca, origem, &staging);
    let _ = std::fs::remove_dir_all(&staging);
    resultado
}

fn importar_backup_staging(
    dir_biblioteca: &Path,
    origem: &Path,
    staging: &Path,
) -> Result<RelatorioBackup, ErroBiblioteca> {
    let mut entrada = File::open(origem)
        .map_err(|_| ErroBiblioteca::ArquivoSumiu(origem.to_string_lossy().into_owned()))?;
    let mut magia = vec![0u8; MAGIA_BACKUP.len()];
    entrada.read_exact(&mut magia).map_err(|_| backup_invalido())?;
    if magia != MAGIA_BACKUP {
        return Err(backup_invalido());
    }
    let mut relatorio = RelatorioBackup::default();
    let mut vistos: Vec<String> = Vec::new();
    let mut prontos: Vec<(PathBuf, PathBuf)> = Vec::new(); // (staging, destino)
    let mut buf = [0u8; 64 * 1024];
    loop {
        let mut tamanho_nome = [0u8; 4];
        entrada.read_exact(&mut tamanho_nome).map_err(|_| backup_invalido())?;
        let tamanho_nome = u32::from_le_bytes(tamanho_nome) as usize;
        if tamanho_nome == 0 {
            break;
        }
        if tamanho_nome > 1024 || relatorio.arquivos >= LIMITE_ENTRADAS_BACKUP {
            return Err(backup_invalido());
        }
        let mut nome = vec![0u8; tamanho_nome];
        entrada.read_exact(&mut nome).map_err(|_| backup_invalido())?;
        let nome = String::from_utf8(nome).map_err(|_| backup_invalido())?;
        if vistos.contains(&nome) {
            return Err(ErroBiblioteca::Io(format!(
                "backup com entrada duplicada: {nome}"
            )));
        }
        vistos.push(nome.clone());
        let mut tamanho = [0u8; 8];
        entrada.read_exact(&mut tamanho).map_err(|_| backup_invalido())?;
        let tamanho = u64::from_le_bytes(tamanho);
        if tamanho > LIMITE_BYTES_ENTRADA_BACKUP
            || relatorio.bytes.saturating_add(tamanho) > LIMITE_BYTES_TOTAL_BACKUP
        {
            return Err(ErroBiblioteca::Io(format!(
                "backup grande demais em “{nome}”; restore recusado"
            )));
        }
        // Espaço livre antes de escrever a entrada.
        if let Some(livre) = espaco_livre_bytes(dir_biblioteca)
            && tamanho > livre
        {
            return Err(ErroBiblioteca::SemEspaco);
        }
        let mut hash_esperado = [0u8; 32];
        entrada.read_exact(&mut hash_esperado).map_err(|_| backup_invalido())?;
        let destino = destino_seguro(dir_biblioteca, &nome)?;
        let arquivo_staging = staging.join(&nome);
        if let Some(pai) = arquivo_staging.parent() {
            std::fs::create_dir_all(pai).map_err(io_erro)?;
        }
        // Streaming para o staging, hasheando no caminho.
        let mut saida = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&arquivo_staging)
            .map_err(io_erro)?;
        let mut hasher = Sha256::new();
        let mut restantes = tamanho;
        while restantes > 0 {
            let quer = restantes.min(buf.len() as u64) as usize;
            let n = entrada.read(&mut buf[..quer]).map_err(|_| backup_invalido())?;
            if n == 0 {
                return Err(backup_invalido());
            }
            hasher.update(&buf[..n]);
            saida.write_all(&buf[..n]).map_err(io_erro)?;
            restantes -= n as u64;
        }
        saida.sync_all().map_err(io_erro)?;
        drop(saida);
        if hasher.finalize().as_slice() != hash_esperado {
            return Err(ErroBiblioteca::Io(format!(
                "backup corrompido em “{nome}” (hash não confere); gere o backup de novo"
            )));
        }
        if destino.is_file() {
            // Dedup só com hash+tamanho do destino conferidos; diferente é
            // conflito — aborta tudo sem tocar na biblioteca.
            let (hash_destino, bytes_destino) = hash_streaming(&destino)?;
            if bytes_destino != tamanho || hash_destino != hash_esperado {
                return Err(ErroBiblioteca::Io(format!(
                    "“{nome}” já existe com conteúdo diferente; restore cancelado sem alterar a biblioteca"
                )));
            }
            relatorio.ja_existiam += 1;
            let _ = std::fs::remove_file(&arquivo_staging);
        } else if destino.exists() {
            return Err(ErroBiblioteca::Io(format!(
                "“{nome}” já existe e não é arquivo; restore cancelado"
            )));
        } else {
            prontos.push((arquivo_staging, destino));
        }
        relatorio.arquivos += 1;
        relatorio.bytes += tamanho;
    }
    // Nada depois do terminador.
    let mut extra = [0u8; 1];
    if entrada.read(&mut extra).map_err(io_erro)? != 0 {
        return Err(backup_invalido());
    }
    // Backup inteiro conferiu: só agora instala (rename + fsync do pai).
    for (origem_staging, destino) in &prontos {
        if let Some(pai) = destino.parent() {
            std::fs::create_dir_all(pai).map_err(io_erro)?;
        }
        std::fs::rename(origem_staging, destino).map_err(io_erro)?;
        if let Some(pai) = destino.parent() {
            sincronizar_diretorio(pai).map_err(io_erro)?;
        }
    }
    Ok(relatorio)
}

fn backup_invalido() -> ErroBiblioteca {
    ErroBiblioteca::FormatoNaoSuportado(
        "arquivo de backup do Lightforge (.lfbak)".into(),
    )
}

fn io_erro(e: io::Error) -> ErroBiblioteca {
    if e.kind() == io::ErrorKind::StorageFull {
        ErroBiblioteca::SemEspaco
    } else {
        ErroBiblioteca::Io(e.to_string())
    }
}

fn destino_seguro(dir_biblioteca: &Path, nome: &str) -> Result<PathBuf, ErroBiblioteca> {
    let partes: Vec<&str> = nome.split('/').collect();
    let nome_ok = !nome.is_empty()
        && !nome.starts_with('/')
        && !nome.contains('\\')
        && !nome.contains(':')
        && !nome.contains('\0')
        && partes
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != "..");
    let permitido = nome_ok
        && match partes.as_slice() {
            ["fila-exportacao.json"] => true,
            ["presets", arquivo] => arquivo.ends_with(".json"),
            ["originais", pasta, arquivo] => {
                pasta.len() == 2
                    && pasta.bytes().all(|b| b.is_ascii_hexdigit())
                    && arquivo.contains('.')
            }
            _ => false,
        };
    if !permitido {
        return Err(ErroBiblioteca::Io(format!(
            "backup com caminho recusado: {nome}"
        )));
    }
    Ok(dir_biblioteca.join(nome))
}


// -------------------------------------------------------------- preset ---

/// Marca d'água com a imagem **dentro** do preset (base64), nunca caminho.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarcaDaguaEmbutida {
    pub mime: String,
    /// 0.0–1.0
    pub opacidade: f32,
    /// "inferior-direita", "inferior-esquerda", "centro"...
    pub posicao: String,
    pub imagem_base64: String,
}

/// Preset de compartilhamento/exportação social do Lightforge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetCompartilhamento {
    pub nome: String,
    pub remover_localizacao: bool,
    pub remover_serie: bool,
    pub marca_dagua: Option<MarcaDaguaEmbutida>,
}

const LIMITE_MARCA_BYTES: usize = 2 * 1024 * 1024;

impl PresetCompartilhamento {
    /// Cria preset embutindo os bytes da marca (PNG/JPEG até 2 MiB).
    pub fn com_marca_dagua(
        nome: &str,
        imagem: &[u8],
        opacidade: f32,
        posicao: &str,
    ) -> Result<Self, ErroBiblioteca> {
        let mime = if imagem.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if imagem.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg"
        } else {
            return Err(ErroBiblioteca::FormatoNaoSuportado(
                "marca d'água (use PNG ou JPEG)".into(),
            ));
        };
        if imagem.len() > LIMITE_MARCA_BYTES {
            return Err(ErroBiblioteca::Io(
                "marca d'água grande demais para embutir no preset (máx. 2 MiB); reduza a imagem"
                    .into(),
            ));
        }
        let opcoes = OpcoesCompartilhamento::default();
        Ok(Self {
            nome: nome.to_string(),
            remover_localizacao: opcoes.remover_localizacao,
            remover_serie: opcoes.remover_serie,
            marca_dagua: Some(MarcaDaguaEmbutida {
                mime: mime.to_string(),
                opacidade: opacidade.clamp(0.0, 1.0),
                posicao: posicao.to_string(),
                imagem_base64: base64_codificar(imagem),
            }),
        })
    }

    /// Bytes da marca embutida, de volta idênticos.
    pub fn bytes_marca_dagua(&self) -> Option<Vec<u8>> {
        self.marca_dagua
            .as_ref()
            .and_then(|m| base64_decodificar(&m.imagem_base64))
    }

    pub fn salvar(&self, dir_biblioteca: &Path) -> Result<PathBuf, ErroBiblioteca> {
        let arquivo = dir_biblioteca
            .join("presets")
            .join(format!("{}.json", crate::biblioteca::nome_seguro(&self.nome)));
        let texto = serde_json::to_string_pretty(self)
            .map_err(|e| ErroBiblioteca::Io(e.to_string()))?;
        gravar_atomico(&arquivo, texto.as_bytes())?;
        Ok(arquivo)
    }

    pub fn carregar(arquivo: &Path) -> Result<Self, ErroBiblioteca> {
        let texto = std::fs::read_to_string(arquivo)
            .map_err(|_| ErroBiblioteca::ArquivoSumiu(arquivo.to_string_lossy().into_owned()))?;
        serde_json::from_str(&texto).map_err(|e| {
            ErroBiblioteca::Io(format!("preset corrompido ({e}); crie o preset de novo"))
        })
    }
}

const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_codificar(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for grupo in bytes.chunks(3) {
        let b = [grupo[0], *grupo.get(1).unwrap_or(&0), *grupo.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        saida.push(BASE64[(n >> 18) as usize & 63] as char);
        saida.push(BASE64[(n >> 12) as usize & 63] as char);
        saida.push(if grupo.len() > 1 { BASE64[(n >> 6) as usize & 63] as char } else { '=' });
        saida.push(if grupo.len() > 2 { BASE64[n as usize & 63] as char } else { '=' });
    }
    saida
}

fn base64_decodificar(texto: &str) -> Option<Vec<u8>> {
    let mut valores = Vec::new();
    for c in texto.bytes() {
        if c == b'=' {
            break;
        }
        valores.push(BASE64.iter().position(|&b| b == c)? as u32);
    }
    let mut saida = Vec::new();
    for grupo in valores.chunks(4) {
        if grupo.len() < 2 {
            return None;
        }
        let mut n = 0u32;
        for i in 0..4 {
            n = (n << 6) | grupo.get(i).copied().unwrap_or(0);
        }
        saida.push((n >> 16) as u8);
        if grupo.len() > 2 {
            saida.push((n >> 8) as u8);
        }
        if grupo.len() > 3 {
            saida.push(n as u8);
        }
    }
    Some(saida)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("lightforge-fila-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn fila_persiste_e_retoma_apos_processo_morto() {
        let dir = dir_teste("retoma");
        let foto = dir.join("originais/ab/hash.jpg");
        let mut fila = FilaExportacao::carregar(&dir).unwrap();
        let id = fila
            .enfileirar(&dir, DestinoExportacao::Galeria, &foto, "IMG_1.jpg")
            .unwrap();
        // Duplicado pendente não entra de novo.
        assert_eq!(
            fila.enfileirar(&dir, DestinoExportacao::Galeria, &foto, "IMG_1.jpg").unwrap(),
            id
        );
        // Simula processo morto no meio: marca em_andamento no arquivo.
        fila.trabalhos[0].estado = EstadoTrabalho::EmAndamento;
        fila.salvar(&dir).unwrap();
        // Nova abertura: volta a pendente e processa.
        let mut fila = FilaExportacao::carregar(&dir).unwrap();
        assert_eq!(fila.pendentes(), 1);
        let mensagens = fila
            .processar(&dir, |t| Ok(format!("exportada {}", t.nome_original)))
            .unwrap();
        assert_eq!(mensagens, vec!["exportada IMG_1.jpg"]);
        assert_eq!(fila.pendentes(), 0);
        assert!(FilaExportacao::carregar(&dir).unwrap().trabalhos.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fila_falha_fica_registrada_e_nao_trava() {
        let dir = dir_teste("falha");
        let mut fila = FilaExportacao::default();
        fila.enfileirar(&dir, DestinoExportacao::Galeria, Path::new("/x/a.jpg"), "a.jpg")
            .unwrap();
        fila.enfileirar(&dir, DestinoExportacao::Compartilhar, Path::new("/x/b.jpg"), "b.jpg")
            .unwrap();
        let mensagens = fila
            .processar(&dir, |t| {
                if t.nome_original == "a.jpg" {
                    Err(ErroBiblioteca::SemEspaco)
                } else {
                    Ok("compartilhada b.jpg".into())
                }
            })
            .unwrap();
        assert_eq!(mensagens.len(), 2);
        assert!(mensagens[0].contains("Apague"), "{}", mensagens[0]);
        let recarregada = FilaExportacao::carregar(&dir).unwrap();
        assert_eq!(recarregada.trabalhos.len(), 1, "falho fica, feito sai");
        assert_eq!(recarregada.trabalhos[0].estado, EstadoTrabalho::Falhou);
        assert!(recarregada.trabalhos[0].ultimo_erro.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fila_antiga_pendente_e_cancelada_nunca_retoma_original() {
        // v18: pendente antigo guardava o caminho do original; retomar
        // exportaria sem ajustes. Cancela tudo, com motivo visível.
        let dir = dir_teste("cancela-antiga");
        let mut fila = FilaExportacao::default();
        fila.enfileirar(&dir, DestinoExportacao::Galeria, Path::new("/x/a.jpg"), "a.jpg")
            .unwrap();
        fila.enfileirar(&dir, DestinoExportacao::Compartilhar, Path::new("/x/b.jpg"), "b.jpg")
            .unwrap();
        assert_eq!(fila.cancelar_todos_pendentes(&dir).unwrap(), 2);
        assert_eq!(fila.pendentes(), 0);
        let recarregada = FilaExportacao::carregar(&dir).unwrap();
        assert_eq!(recarregada.trabalhos.len(), 2);
        assert!(recarregada.trabalhos.iter().all(|t| {
            t.estado == EstadoTrabalho::Falhou
                && t.ultimo_erro.as_deref().is_some_and(|e| e.contains("sem seus ajustes"))
        }));
        // Segunda vez: nada pendente, nada muda.
        let mut fila = recarregada;
        assert_eq!(fila.cancelar_todos_pendentes(&dir).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_ida_e_volta_com_dedup_e_hash() {
        let dir = dir_teste("backup");
        let foto = dir.join("originais/ab/hash.jpg");
        std::fs::create_dir_all(foto.parent().unwrap()).unwrap();
        std::fs::write(&foto, b"jpeg-bytes").unwrap();
        let preset = PresetCompartilhamento::com_marca_dagua(
            "instagram",
            b"\x89PNG\r\n\x1a\nlogo",
            0.8,
            "inferior-direita",
        )
        .unwrap();
        preset.salvar(&dir).unwrap();
        let arquivo = dir.join("backup.lfbak");
        let relatorio = exportar_backup(&dir, &arquivo).unwrap();
        assert_eq!(relatorio.arquivos, 2);
        // Restaura em biblioteca nova: tudo volta idêntico.
        let outra = dir_teste("backup-restaura");
        let relatorio = importar_backup(&outra, &arquivo).unwrap();
        assert_eq!(relatorio.arquivos, 2);
        assert_eq!(
            std::fs::read(outra.join("originais/ab/hash.jpg")).unwrap(),
            b"jpeg-bytes"
        );
        // Restaurar de novo: dedup, nada sobrescrito.
        let relatorio = importar_backup(&outra, &arquivo).unwrap();
        assert_eq!(relatorio.ja_existiam, 2);
        // Arquivo que não é backup: erro acionável.
        let lixo = dir.join("lixo.lfbak");
        std::fs::write(&lixo, b"nao e backup").unwrap();
        assert!(importar_backup(&outra, &lixo).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outra);
    }

    #[test]
    fn backup_recusa_travessia_de_caminho() {
        assert!(destino_seguro(Path::new("/biblio"), "../fora.jpg").is_err());
        assert!(destino_seguro(Path::new("/biblio"), "originais/../../fora").is_err());
        assert!(destino_seguro(Path::new("/biblio"), "/etc/passwd").is_err());
        assert!(destino_seguro(Path::new("/biblio"), "originais/ab/hash.jpg").is_ok());
    }

    #[test]
    fn preset_embute_marca_sem_caminho() {
        let dir = dir_teste("preset");
        let png = b"\x89PNG\r\n\x1a\nbytes-da-logo";
        let preset =
            PresetCompartilhamento::com_marca_dagua("whatsapp", png, 0.5, "centro").unwrap();
        assert!(preset.remover_localizacao && preset.remover_serie);
        let arquivo = preset.salvar(&dir).unwrap();
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(!texto.contains("/storage"), "sem caminho no preset: {texto}");
        assert!(texto.contains("imagem_base64"));
        let de_volta = PresetCompartilhamento::carregar(&arquivo).unwrap();
        assert_eq!(de_volta.bytes_marca_dagua().unwrap(), png);
        // Marca que não é imagem: erro acionável.
        assert!(PresetCompartilhamento::com_marca_dagua("x", b"texto", 0.5, "centro").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fila_corrompida_vai_para_quarentena() {
        let dir = dir_teste("quarentena");
        std::fs::write(dir.join("fila-exportacao.json"), "{quebrado").unwrap();
        let erro = FilaExportacao::carregar(&dir).unwrap_err();
        assert!(erro.texto().contains("isolada"), "{}", erro.texto());
        assert!(!dir.join("fila-exportacao.json").exists());
        let quarentenas: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrompida"))
            .collect();
        assert_eq!(quarentenas.len(), 1, "arquivo preservado, não zerado");
        // Próxima abertura: fila vazia utilizável.
        assert!(FilaExportacao::carregar(&dir).unwrap().trabalhos.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn aguardando_permissao_retoma_e_share_nao_retoma_sozinho() {
        let dir = dir_teste("permissao");
        let mut fila = FilaExportacao::default();
        fila.enfileirar(&dir, DestinoExportacao::Galeria, Path::new("/x/a.jpg"), "a.jpg").unwrap();
        fila.enfileirar(&dir, DestinoExportacao::Compartilhar, Path::new("/x/b.jpg"), "b.jpg").unwrap();
        // Abertura: share pendente vira falha visível, galeria processa.
        assert_eq!(fila.cancelar_compartilhamentos_pendentes(&dir).unwrap(), 1);
        let msgs = fila
            .processar_destino(&dir, DestinoExportacao::Galeria, |_| {
                Err(ErroBiblioteca::AguardandoPermissaoGaleria("a.jpg".into()))
            })
            .unwrap();
        assert_eq!(msgs.len(), 1);
        let recarregada = FilaExportacao::carregar(&dir).unwrap();
        assert!(recarregada.trabalhos.iter().any(|t| t.estado == EstadoTrabalho::AguardandoPermissao));
        assert!(recarregada.trabalhos.iter().any(|t| t.estado == EstadoTrabalho::Falhou));
        // Permissão concedida: processar (manual) retoma o aguardando.
        let mut fila = recarregada;
        let msgs = fila.processar(&dir, |_| Ok("salva".into())).unwrap();
        assert_eq!(msgs, vec!["salva"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_conflito_e_truncado_nao_instalam_nada() {
        let dir = dir_teste("backup-hostil");
        let foto = dir.join("originais/ab/hash.jpg");
        std::fs::create_dir_all(foto.parent().unwrap()).unwrap();
        std::fs::write(&foto, b"original").unwrap();
        let arquivo = dir.join("b.lfbak");
        exportar_backup(&dir, &arquivo).unwrap();
        // Destino com conteúdo diferente no mesmo caminho: conflito, intacto.
        let outra = dir_teste("backup-conflito");
        let foto2 = outra.join("originais/ab/hash.jpg");
        std::fs::create_dir_all(foto2.parent().unwrap()).unwrap();
        std::fs::write(&foto2, b"diferente!").unwrap();
        assert!(importar_backup(&outra, &arquivo).is_err());
        assert_eq!(std::fs::read(&foto2).unwrap(), b"diferente!");
        // Truncado: staging não instala nada.
        let bytes = std::fs::read(&arquivo).unwrap();
        let truncado = dir.join("t.lfbak");
        std::fs::write(&truncado, &bytes[..bytes.len() - 3]).unwrap();
        let terceira = dir_teste("backup-truncado");
        assert!(importar_backup(&terceira, &truncado).is_err());
        assert!(!terceira.join("originais/ab/hash.jpg").exists());
        // Lixo depois do terminador: recusado.
        let mut com_lixo = bytes.clone();
        com_lixo.push(0xFF);
        let lixo = dir.join("l.lfbak");
        std::fs::write(&lixo, com_lixo).unwrap();
        assert!(importar_backup(&terceira, &lixo).is_err());
        // Backup que falha não substitui o destino anterior.
        let vazio = dir_teste("backup-vazio");
        let destino = vazio.join("anterior.lfbak");
        std::fs::write(&destino, b"anterior").unwrap();
        assert!(exportar_backup(&vazio, &destino).is_err());
        assert_eq!(std::fs::read(&destino).unwrap(), b"anterior");
        for d in [&dir, &outra, &terceira, &vazio] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
