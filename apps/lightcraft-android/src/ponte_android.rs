//! Ponte Rust ↔ Android da biblioteca copy-in (só `target_os = "android"`).
//!
//! O Java (`LightforgeActivity`) só entrega URIs e copia bytes; toda decisão
//! — classificar intent, deduplicar por hash, guarda de GPS, texto pt-BR —
//! mora em [`crate::biblioteca`], testável sem aparelho. Aqui fica o JNI, a
//! fila de eventos para a UI e o trabalho em thread separada (import/export
//! nunca travam a janela, e nenhuma falha termina em silêncio: tudo vira
//! mensagem na fila).

use std::path::PathBuf;
use std::sync::Mutex;

use android_activity::AndroidApp;
use jni::objects::{Global, JObject, JObjectArray, JString};
use jni::{EnvUnowned, JValue, JavaVM, jni_sig, jni_str};

use crate::biblioteca::{
    ErroBiblioteca, FotoImportada, OpcoesCompartilhamento, RelatorioImportacao, analisar_uri,
    classificar_intent_completo, detectar_formato_magic, importar_arquivo_temporario,
    limpar_part_orfaos, nome_temporario_unico, planejar_exportacao,
    sanitizar_copia_compartilhamento, verificar_compartilhamento_seguro,
};
use crate::fila_backup::{
    DestinoExportacao, FilaExportacao, TrabalhoExportacao, com_fila_exclusiva, exportar_backup,
    importar_backup,
};

/// Evento para a UI drenar a cada frame.
pub enum EventoPonte {
    /// URIs validadas esperando importação (picker/share/Abrir com).
    ImportarUris(Vec<String>),
    /// Fotos já copiadas para o sandbox (picker/share/câmera): o host
    /// coloca no catálogo do engine, que é quem mostra na grade e abre
    /// no editor. Sem este passo a foto existia no disco e não na tela.
    FotosCopiadas(Vec<FotoImportada>),
    /// Backup restaurado: reconciliar originais com o catálogo.
    ReconciliarCatalogo,
    /// Texto pt-BR pronto para a tela (sucesso, duplicado ou erro acionável).
    Mensagem(String),
}

// Atualizáveis (não OnceLock): a Activity é recriada (rotação/processo) e a
// ponte tem de apontar para a viva, não para a primeira que morreu.
static VM: Mutex<Option<JavaVM>> = Mutex::new(None);
static ACTIVITY: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);
static DIR_BIBLIOTECA: Mutex<Option<PathBuf>> = Mutex::new(None);
static FILA: Mutex<Vec<EventoPonte>> = Mutex::new(Vec::new());
static ULTIMA_FOTO: Mutex<Option<FotoImportada>> = Mutex::new(None);

fn enfileirar(evento: EventoPonte) {
    if let Ok(mut fila) = FILA.lock() {
        fila.push(evento);
    }
}

fn mensagem(texto: String) {
    enfileirar(EventoPonte::Mensagem(texto));
}

/// Drena os eventos pendentes (a UI chama a cada frame).
pub fn drenar_eventos() -> Vec<EventoPonte> {
    FILA.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
}

/// Última foto importada nesta sessão (alvo rápido dos botões
/// galeria/compartilhar do cartão; a grade mostra todas pelo catálogo).
pub fn ultima_foto() -> Option<FotoImportada> {
    ULTIMA_FOTO.lock().ok().and_then(|f| f.clone())
}

/// Liga a ponte: guarda VM/Activity e a pasta da biblioteca no sandbox.
/// Chamado pelo `android_main` antes de abrir a janela; intents que chegarem
/// antes (share com o app fechado) ficam na fila e são drenados pela UI.
/// Devolve a pasta da biblioteca para o host abrir o catálogo do engine
/// nela (`catalogo::abrir_biblioteca`); `None` = sem sandbox, e a mensagem
/// acionável já foi para a fila.
pub fn inicializar(app: &AndroidApp) -> Option<PathBuf> {
    // SAFETY: ponteiros do android-activity, válidos durante a vida do app;
    // a Activity vira referência global JNI para sobreviver entre threads.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
    let global = vm.attach_current_thread(|env| {
        // SAFETY: activity_as_ptr é a Activity viva do NativeActivity.
        let activity = unsafe { JObject::from_raw(env, activity_raw) };
        env.new_global_ref(&activity)
    });
    match global {
        Ok(global) => {
            if let Ok(mut a) = ACTIVITY.lock() {
                *a = Some(global);
            }
            if let Ok(mut v) = VM.lock() {
                *v = Some(vm);
            }
        }
        Err(erro) => {
            log::error!("Ponte da biblioteca não ligou: {erro}");
            mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        }
    }
    match app.internal_data_path() {
        Some(dir) => {
            let biblioteca = dir.join("biblioteca");
            if let Ok(mut d) = DIR_BIBLIOTECA.lock() {
                *d = Some(biblioteca.clone());
            }
            let retorno = biblioteca.clone();
            // Abertura: limpa .part órfãos e retoma só a galeria.
            // Compartilhar pendente nunca reabre o chooser sozinho.
            std::thread::spawn(move || {
                limpar_part_orfaos(&biblioteca.join("tmp"));
                limpar_part_orfaos(&biblioteca);
                if let Some(cache) = dir_cache_compartilhar() {
                    limpar_part_orfaos(&cache);
                }
                com_fila_exclusiva(|| {
                    match FilaExportacao::carregar(&biblioteca) {
                        Ok(mut fila) => {
                            match fila.cancelar_compartilhamentos_pendentes(&biblioteca) {
                                Ok(n) if n > 0 => mensagem(format!(
                                    "{n} compartilhamento(s) nao foram retomados sozinhos. Toque em Compartilhar de novo."
                                )),
                                Ok(_) => {}
                                Err(e) => mensagem(e.texto()),
                            }
                            if fila.pendentes() > 0 {
                                mensagem(format!(
                                    "Retomando {} exportacao(oes) para a galeria que ficaram pendentes.",
                                    fila.pendentes()
                                ));
                                match fila.processar_destino(
                                    &biblioteca,
                                    DestinoExportacao::Galeria,
                                    executar_trabalho,
                                ) {
                                    Ok(mensagens) => mensagens.into_iter().for_each(mensagem),
                                    Err(e) => mensagem(e.texto()),
                                }
                            }
                        }
                        Err(e) => mensagem(e.texto()),
                    }
                });
            });
            Some(retorno)
        }
        None => {
            mensagem(ErroBiblioteca::PonteIndisponivel.texto());
            None
        }
    }
}

fn dir_biblioteca() -> Result<PathBuf, ErroBiblioteca> {
    DIR_BIBLIOTECA
        .lock()
        .ok()
        .and_then(|d| d.clone())
        .ok_or(ErroBiblioteca::PonteIndisponivel)
}

fn dir_cache_compartilhar() -> Option<PathBuf> {
    let dir = dir_biblioteca().ok()?;
    dir.parent()
        .and_then(|files| files.parent())
        .map(|raiz| raiz.join("cache").join("compartilhar"))
}

/// Chama um método da Activity que devolve `String[]` (status + detalhe).
/// Qualquer exceção Java vira erro acionável — nunca atravessa o JNI.
fn chamar_strings(
    metodo: &str,
    assinatura: &str,
    argumentos: &[&str],
) -> Result<Vec<String>, ErroBiblioteca> {
    let vm_guard = VM.lock().map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
    let vm = vm_guard.as_ref().ok_or(ErroBiblioteca::PonteIndisponivel)?;
    let activity_guard = ACTIVITY.lock().map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
    let activity = activity_guard
        .as_ref()
        .ok_or(ErroBiblioteca::PonteIndisponivel)?;
    // As assinaturas são fixas por método; o match mantém o jni_sig! em
    // tempo de compilação sem macro dinâmica.
    let resultado = vm.attach_current_thread(|env| -> jni::errors::Result<Vec<String>> {
        let mut args = Vec::new();
        let mut objetos = Vec::new();
        for argumento in argumentos {
            objetos.push(env.new_string(argumento)?);
        }
        for objeto in &objetos {
            args.push(JValue::Object(objeto));
        }
        let retorno = match (metodo, assinatura) {
            ("copiarUri", _) => env.call_method(
                activity.as_obj(),
                jni_str!("copiarUri"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)[Ljava/lang/String;"),
                &args,
            )?,
            ("exportarParaGaleria", _) => env.call_method(
                activity.as_obj(),
                jni_str!("exportarParaGaleria"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)[Ljava/lang/String;"
                ),
                &args,
            )?,
            ("compartilhar", _) => env.call_method(
                activity.as_obj(),
                jni_str!("compartilhar"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)[Ljava/lang/String;"
                ),
                &args,
            )?,
            _ => {
                // Error e #[non_exhaustive]: MethodNotFound nao se constroi
                // fora do crate jni. Metodo desconhecido = ponte indisponivel.
                log::error!("metodo desconhecido na ponte: {metodo}");
                return Err(jni::errors::Error::EnvMethodNotFound("metodo desconhecido na ponte"));
            }
        };
        let array = JObjectArray::<JString>::cast_local(env, retorno.l()?)?;
        let mut textos = Vec::new();
        for i in 0..array.len(env)? {
            let item = array.get_element(env, i)?;
            textos.push(item.mutf8_chars(env)?.to_str().into_owned());
        }
        Ok(textos)
    });
    resultado.map_err(|erro| {
        log::error!("Chamada {metodo} falhou na ponte: {erro}");
        ErroBiblioteca::PonteIndisponivel
    })
}

/// Botão "Câmera manual": abre a CameraManualActivity (Camera2/DNG).
/// A permissão CAMERA é pedida lá dentro, só ao abrir; negada volta como
/// mensagem pt-BR pelo callback, nunca crash.
pub fn abrir_camera() {
    let (Ok(vm_guard), Ok(activity_guard)) = (VM.lock(), ACTIVITY.lock()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let (Some(vm), Some(activity)) = (vm_guard.as_ref(), activity_guard.as_ref()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let resultado = vm.attach_current_thread(|env| {
        env.call_method(
            activity.as_obj(),
            jni_str!("abrirCameraManual"),
            jni_sig!("()V"),
            &[],
        )
        .map(|_| ())
    });
    if let Err(erro) = resultado {
        log::error!("abrirCameraManual falhou: {erro}");
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
    }
}

/// Botão "Importar da galeria": abre o photo picker (sem permissão).
pub fn abrir_seletor() {
    let (Ok(vm_guard), Ok(activity_guard)) = (VM.lock(), ACTIVITY.lock()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let (Some(vm), Some(activity)) = (vm_guard.as_ref(), activity_guard.as_ref()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let resultado = vm.attach_current_thread(|env| {
        env.call_method(
            activity.as_obj(),
            jni_str!("abrirSeletorFotos"),
            jni_sig!("()V"),
            &[],
        )
        .map(|_| ())
    });
    if let Err(erro) = resultado {
        log::error!("abrirSeletorFotos falhou: {erro}");
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
    }
}

/// Importa as URIs em thread separada: URI → bytes (Java) → tmp no sandbox →
/// hash/dedup (Rust) → relatório pt-BR na fila. Cada URI conta.
pub fn importar_uris(uris: Vec<String>) {
    std::thread::spawn(move || {
        let dir = match dir_biblioteca() {
            Ok(dir) => dir,
            Err(e) => return mensagem(e.texto()),
        };
        let mut relatorio = RelatorioImportacao::default();
        for (indice, uri) in uris.iter().enumerate() {
            let _ = indice;
            relatorio.registrar(importar_uma(&dir, uri));
        }
        if let Some(foto) = relatorio.importadas.last() {
            if let Ok(mut ultima) = ULTIMA_FOTO.lock() {
                *ultima = Some(foto.clone());
            }
        }
        // Copiada não é o fim: o host coloca no catálogo (grade/editor) e
        // é ele quem anuncia "já está na grade". Falha da cópia continua
        // nomeada aqui, nenhuma some atrás do sucesso das outras.
        if relatorio.importadas.is_empty() || relatorio.tem_falha() || relatorio.cancelado {
            mensagem(relatorio.resumo());
        }
        if !relatorio.importadas.is_empty() {
            enfileirar(EventoPonte::FotosCopiadas(relatorio.importadas));
        }
    });
}

fn importar_uma(dir: &std::path::Path, uri: &str) -> Result<FotoImportada, ErroBiblioteca> {
    analisar_uri(uri)?;
    // Único por sequência+pid: imports simultâneos não se sobrescrevem.
    let tmp = dir.join("tmp").join(nome_temporario_unico("chegada", "part"));
    if let Some(pai) = tmp.parent() {
        std::fs::create_dir_all(pai).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
    }
    let resposta = chamar_strings("copiarUri", "", &[uri, &tmp.to_string_lossy()])?;
    let status = resposta.first().map(String::as_str).unwrap_or("io");
    if status != "ok" {
        let _ = std::fs::remove_file(&tmp);
        return Err(ErroBiblioteca::de_codigo_java(
            status,
            resposta.get(1).map(String::as_str).unwrap_or(""),
        ));
    }
    let nome = resposta.get(1).cloned().unwrap_or_else(|| "foto".into());
    let mime = resposta.get(2).map(String::as_str).filter(|m| !m.is_empty());
    importar_arquivo_temporario(dir, &tmp, &nome, mime)
}

/// Teto da cópia de compartilhamento (decode inteiro em RAM no engine).
const LIMITE_COPIA_BYTES: u64 = 256 * 1024 * 1024;

/// Prepara a cópia que sai do app: **nunca o original byte a byte**.
/// JPEG/PNG/WebP passam primeiro pelo sanitizador estrito (magic, truncado
/// e metadado comprimido recusados/removidos) e depois são re-encodados
/// pelo engine de codecs a partir dos pixels, sem metadado nenhum.
/// TIFF/GIF/BMP/JXL/PSD idem via decode do engine para JPEG/PNG.
/// RAW/HEIC que o engine não decodifica aqui: fail-closed com ação.
fn preparar_copia_segura(foto: &FotoImportada) -> Result<(Vec<u8>, &'static str), ErroBiblioteca> {
    let meta = std::fs::metadata(&foto.caminho)
        .map_err(|_| ErroBiblioteca::ArquivoSumiu(foto.nome_original.clone()))?;
    if meta.len() == 0 {
        return Err(ErroBiblioteca::ArquivoVazio(foto.nome_original.clone()));
    }
    if meta.len() > LIMITE_COPIA_BYTES {
        return Err(ErroBiblioteca::LocalizacaoNaoVerificavel(
            "arquivo grande demais para a cópia segura".into(),
        ));
    }
    let originais = std::fs::read(&foto.caminho)
        .map_err(|_| ErroBiblioteca::ArquivoSumiu(foto.nome_original.clone()))?;
    let opcoes = OpcoesCompartilhamento::default();
    let real = detectar_formato_magic(&originais);
    let base = match real {
        Some("jpg" | "png" | "webp") => {
            sanitizar_copia_compartilhamento(&originais, real.unwrap_or(""), opcoes)?.0
        }
        _ => originais,
    };
    let decodificada = lightcraft_codecs::decode(
        &base,
        lightcraft_codecs::DecodeOptions { max_size: None, max_pixels: 150_000_000 },
    )
    .map_err(|_| {
        ErroBiblioteca::LocalizacaoNaoVerificavel(
            foto.caminho
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_else(|| "foto".into()),
        )
    })?;
    let orientacao = decodificada.orientation;
    let tem_alpha = decodificada.has_alpha;
    let mut pixels = decodificada.to_srgb8();
    aplicar_orientacao(&mut pixels, orientacao);
    let imagem = lightcraft_codecs::EncodeImage::rgba8(&pixels);
    let meta_vazia = lightcraft_codecs::EncodeMeta::default();
    let (bytes, ext) = match real {
        Some("png") => (
            lightcraft_codecs::encode_png(&imagem, &meta_vazia),
            "png",
        ),
        Some("webp") => (
            lightcraft_codecs::encode_webp_lossless(&imagem, &meta_vazia),
            "webp",
        ),
        _ if tem_alpha => (lightcraft_codecs::encode_png(&imagem, &meta_vazia), "png"),
        _ => (
            lightcraft_codecs::encode_jpeg(
                &imagem,
                92,
                lightcraft_codecs::ChromaSubsampling::S420,
                &meta_vazia,
            ),
            "jpg",
        ),
    };
    let bytes = bytes.map_err(|e| ErroBiblioteca::Io(format!("re-encode da cópia segura: {e}")))?;
    // A cópia final confere na guarda antes de qualquer saída.
    verificar_compartilhamento_seguro(&bytes, ext, opcoes)?;
    if detectar_formato_magic(&bytes) != Some(ext) {
        return Err(ErroBiblioteca::LocalizacaoNaoVerificavel(ext.into()));
    }
    Ok((bytes, ext))
}

/// Aplica a orientação EXIF aos pixels (o re-encode não carrega EXIF,
/// então a rotação tem de estar nos pixels, não no metadado removido).
fn aplicar_orientacao(img: &mut lightcraft_raster::Rgba8, orientacao: u16) {
    if !(2..=8).contains(&orientacao) {
        return;
    }
    let (w, h) = (img.width, img.height);
    let (nw, nh) = if orientacao >= 5 { (h, w) } else { (w, h) };
    let mut saida = vec![[0u8; 4]; nw * nh];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match orientacao {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                _ => (y, w - 1 - x), // 8
            };
            saida[ny * nw + nx] = img.data[y * w + x];
        }
    }
    img.width = nw;
    img.height = nh;
    img.data = saida;
}

/// Botão "Salvar na galeria": enfileira na fila persistente e processa.
/// Se o processo morrer no meio, retoma na próxima abertura.
pub fn exportar_ultima_para_galeria() {
    enfileirar_e_processar(DestinoExportacao::Galeria);
}

/// Botão "Compartilhar": idem, via fila persistente, sem GPS/série.
pub fn compartilhar_ultima() {
    enfileirar_e_processar(DestinoExportacao::Compartilhar);
}

fn enfileirar_e_processar(destino: DestinoExportacao) {
    std::thread::spawn(move || {
        let Some(foto) = ultima_foto() else {
            return mensagem("Importe uma foto primeiro.".into());
        };
        let dir = match dir_biblioteca() {
            Ok(dir) => dir,
            Err(e) => return mensagem(e.texto()),
        };
        // Um worker só: carregar+enfileirar+processar sob a mesma trava.
        com_fila_exclusiva(|| {
            let resultado = FilaExportacao::carregar(&dir).and_then(|mut fila| {
                fila.enfileirar(&dir, destino, &foto.caminho, &foto.nome_original)?;
                fila.processar(&dir, executar_trabalho)
            });
            match resultado {
                Ok(mensagens) => mensagens.into_iter().for_each(mensagem),
                Err(e) => mensagem(e.texto()),
            }
        });
    });
}

/// Processa a fila persistente (toque do usuário / permissão concedida).
fn processar_fila() {
    let dir = match dir_biblioteca() {
        Ok(dir) => dir,
        Err(e) => return mensagem(e.texto()),
    };
    com_fila_exclusiva(|| {
        let resultado = FilaExportacao::carregar(&dir)
            .and_then(|mut fila| fila.processar(&dir, executar_trabalho));
        match resultado {
            Ok(mensagens) => mensagens.into_iter().for_each(mensagem),
            Err(e) => mensagem(e.texto()),
        }
    });
}

fn foto_do_trabalho(trabalho: &TrabalhoExportacao) -> FotoImportada {
    FotoImportada {
        caminho: PathBuf::from(&trabalho.caminho),
        hash: String::new(),
        bytes: 0,
        duplicada: false,
        nome_original: trabalho.nome_original.clone(),
    }
}

fn executar_trabalho(trabalho: &TrabalhoExportacao) -> Result<String, ErroBiblioteca> {
    let foto = foto_do_trabalho(trabalho);
    // Cópia re-encodada/sanitizada; o original nunca sai do sandbox.
    let (bytes, ext) = preparar_copia_segura(&foto)?;
    let plano = planejar_exportacao(&foto.nome_original, ext, OpcoesCompartilhamento::default())?;
    let cache = dir_cache_compartilhar().ok_or(ErroBiblioteca::PonteIndisponivel)?;
    std::fs::create_dir_all(&cache).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
    match trabalho.destino {
        DestinoExportacao::Galeria => {
            // Temporário único: duas exportações não se sobrescrevem e o
            // Java copia da cópia segura, não do original.
            let tmp = cache.join(nome_temporario_unico("exportar", ext));
            let resultado = (|| -> Result<String, ErroBiblioteca> {
                std::fs::write(&tmp, &bytes).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
                let resposta = chamar_strings(
                    "exportarParaGaleria",
                    "",
                    &[&tmp.to_string_lossy(), &plano.nome, plano.mime],
                )?;
                match resposta.first().map(String::as_str) {
                    Some("ok") => Ok(format!(
                        "Salva na galeria em {}/{} (sem localização nem número de série).",
                        plano.pasta_relativa, plano.nome
                    )),
                    Some(codigo) => Err(ErroBiblioteca::de_codigo_java(
                        codigo,
                        resposta.get(1).map(String::as_str).unwrap_or(&plano.nome),
                    )),
                    None => Err(ErroBiblioteca::PonteIndisponivel),
                }
            })();
            // Aguardando permissão mantém o temporário para a retomada
            // reler? Não: a retomada re-prepara a cópia do original.
            let _ = std::fs::remove_file(&tmp);
            resultado
        }
        DestinoExportacao::Compartilhar => {
            // Nome único por compartilhamento: o outro app lê este arquivo
            // depois; um segundo share não pode trocar os bytes embaixo dele.
            let nome = format!(
                "{}-{}",
                nome_temporario_unico("foto", ""),
                plano.nome
            );
            let destino = cache.join(&nome);
            std::fs::write(&destino, &bytes).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
            let resposta = chamar_strings(
                "compartilhar",
                "",
                &[&nome, plano.mime, "Compartilhar foto do Lightforge"],
            )?;
            match resposta.first().map(String::as_str) {
                Some("ok") => Ok(
                    "Escolha o app para compartilhar (cópia sem localização nem número de série)."
                        .into(),
                ),
                Some(codigo) => {
                    let _ = std::fs::remove_file(&destino);
                    Err(ErroBiblioteca::de_codigo_java(
                        codigo,
                        resposta.get(1).map(String::as_str).unwrap_or(&plano.nome),
                    ))
                }
                None => Err(ErroBiblioteca::PonteIndisponivel),
            }
        }
    }
}

/// Botão "Exportar backup": biblioteca inteira num arquivo único .lfbak,
/// entregue pelo share sheet (o usuário guarda onde quiser).
pub fn exportar_backup_biblioteca() {
    std::thread::spawn(|| {
        let resultado = (|| -> Result<String, ErroBiblioteca> {
            let dir = dir_biblioteca()?;
            let cache = dir_cache_compartilhar().ok_or(ErroBiblioteca::PonteIndisponivel)?;
            std::fs::create_dir_all(&cache).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
            // Único: backup novo não troca os bytes de um share anterior.
            let nome = format!("{}.lfbak", nome_temporario_unico("lightforge-biblioteca", ""));
            let relatorio = com_fila_exclusiva(|| exportar_backup(&dir, &cache.join(&nome)))?;
            let resposta = chamar_strings(
                "compartilhar",
                "",
                &[&nome, "application/octet-stream", "Guardar backup do Lightforge"],
            )?;
            match resposta.first().map(String::as_str) {
                Some("ok") => Ok(relatorio.resumo("pronto para guardar")),
                Some(codigo) => Err(ErroBiblioteca::de_codigo_java(codigo, &nome)),
                None => Err(ErroBiblioteca::PonteIndisponivel),
            }
        })();
        mensagem(match resultado {
            Ok(texto) => texto,
            Err(e) => e.texto(),
        });
    });
}

/// Botão "Restaurar backup": abre o seletor de documentos do sistema.
pub fn abrir_seletor_backup() {
    let (Ok(vm_guard), Ok(activity_guard)) = (VM.lock(), ACTIVITY.lock()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let (Some(vm), Some(activity)) = (vm_guard.as_ref(), activity_guard.as_ref()) else {
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        return;
    };
    let resultado = vm.attach_current_thread(|env| {
        env.call_method(
            activity.as_obj(),
            jni_str!("abrirSeletorBackup"),
            jni_sig!("()V"),
            &[],
        )
        .map(|_| ())
    });
    if let Err(erro) = resultado {
        log::error!("abrirSeletorBackup falhou: {erro}");
        mensagem(ErroBiblioteca::PonteIndisponivel.texto());
    }
}

fn restaurar_backup(uri: String) {
    std::thread::spawn(move || {
        let resultado = (|| -> Result<String, ErroBiblioteca> {
            let dir = dir_biblioteca()?;
            let tmp = dir.join("tmp").join(nome_temporario_unico("backup-chegou", "lfbak"));
            if let Some(pai) = tmp.parent() {
                std::fs::create_dir_all(pai).map_err(|_| ErroBiblioteca::PonteIndisponivel)?;
            }
            let resposta = chamar_strings("copiarUri", "", &[&uri, &tmp.to_string_lossy()])?;
            match resposta.first().map(String::as_str) {
                Some("ok") => {}
                Some(codigo) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(ErroBiblioteca::de_codigo_java(
                        codigo,
                        resposta.get(1).map(String::as_str).unwrap_or("backup"),
                    ));
                }
                None => return Err(ErroBiblioteca::PonteIndisponivel),
            }
            let relatorio = com_fila_exclusiva(|| importar_backup(&dir, &tmp));
            let _ = std::fs::remove_file(&tmp);
            Ok(relatorio?.resumo("restaurado"))
        })();
        let restaurou = resultado.is_ok();
        mensagem(match resultado {
            Ok(texto) => texto,
            Err(e) => e.texto(),
        });
        if restaurou {
            // Originais restaurados entram na grade pelo catálogo.
            enfileirar(EventoPonte::ReconciliarCatalogo);
        }
    });
}

// ---- callbacks nativos chamados pelo Java ----

fn textos<'local>(
    env: &mut jni::Env<'local>,
    array: &JObjectArray<'local, JString<'local>>,
) -> Vec<String> {
    let mut saida = Vec::new();
    if let Ok(total) = array.len(env) {
        for i in 0..total {
            if let Ok(item) = array.get_element(env, i)
                && let Ok(chars) = item.mutf8_chars(env)
            {
                saida.push(chars.to_str().into_owned());
            }
        }
    }
    saida
}

fn texto_opcional<'local>(env: &mut jni::Env<'local>, valor: &JString<'local>) -> Option<String> {
    if valor.is_null() {
        return None;
    }
    valor.mutf8_chars(env).ok().map(|c| c.to_str().into_owned())
}

/// Share intent / "Abrir com" (onCreate e onNewIntent do Java).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeIntent<'local>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    acao: JString<'local>,
    tipo: JString<'local>,
    uris: JObjectArray<'local, JString<'local>>,
) {
    let _ = env.with_env(|env| -> jni::errors::Result<()> {
        let acao = texto_opcional(env, &acao).unwrap_or_default();
        let tipo = texto_opcional(env, &tipo);
        let uris = textos(env, &uris);
        match classificar_intent_completo(&acao, tipo.as_deref(), &uris) {
            Ok(classificacao) => {
                // Todas as falhas na tela; as boas importam mesmo assim.
                for falha in &classificacao.falhas {
                    mensagem(falha.texto());
                }
                if classificacao.boas.is_empty() {
                    if classificacao.falhas.is_empty() {
                        mensagem(ErroBiblioteca::SemFoto.texto());
                    }
                } else {
                    enfileirar(EventoPonte::ImportarUris(classificacao.boas));
                }
            }
            Err(e) => mensagem(e.texto()),
        }
        Ok(())
    });
}

/// Resultado do photo picker / seletor de documentos.
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeSeletorResultado<
    'local,
>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    uris: JObjectArray<'local, JString<'local>>,
    cancelado: bool,
) {
    let _ = env.with_env(|env| -> jni::errors::Result<()> {
        if cancelado {
            mensagem(ErroBiblioteca::Cancelado.texto());
            return Ok(());
        }
        let uris = textos(env, &uris);
        if uris.is_empty() {
            mensagem(ErroBiblioteca::SemFoto.texto());
        } else {
            enfileirar(EventoPonte::ImportarUris(uris));
        }
        Ok(())
    });
}

/// Avisos assíncronos do Java (permissão da galeria, exportação antiga...).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeMensagem<'local>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    codigo: JString<'local>,
    detalhe: JString<'local>,
) {
    let _ = env.with_env(|env| -> jni::errors::Result<()> {
        let codigo = texto_opcional(env, &codigo).unwrap_or_default();
        let detalhe = texto_opcional(env, &detalhe).unwrap_or_default();
        if codigo == "abrir-seletor" {
            abrir_seletor();
        } else if codigo == "permissao-concedida" {
            // Retoma pela fila (cópia segura re-preparada), nunca pelo
            // atalho antigo do Java com o arquivo original.
            std::thread::spawn(processar_fila);
        } else if codigo == "permissao-negada" {
            std::thread::spawn(|| {
                if let Ok(dir) = dir_biblioteca() {
                    com_fila_exclusiva(|| {
                        match FilaExportacao::carregar(&dir)
                            .and_then(|mut fila| fila.falhar_aguardando_permissao(&dir))
                        {
                            Ok(mensagens) => mensagens.into_iter().for_each(mensagem),
                            Err(e) => mensagem(e.texto()),
                        }
                    });
                }
            });
        } else if codigo == "exportada" {
            mensagem(format!("Salva na galeria em Pictures/Lightforge/{detalhe} (sem localização)."));
        } else {
            mensagem(ErroBiblioteca::de_codigo_java(&codigo, &detalhe).texto());
        }
        Ok(())
    });
}

/// Resultado do seletor de backup (documentos do sistema).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeBackupResultado<
    'local,
>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    uri: JString<'local>,
    cancelado: bool,
) {
    let _ = env.with_env(|env| -> jni::errors::Result<()> {
        if cancelado {
            mensagem("Restauração de backup cancelada.".into());
            return Ok(());
        }
        match texto_opcional(env, &uri) {
            Some(uri) if !uri.is_empty() => restaurar_backup(uri),
            _ => mensagem(ErroBiblioteca::SemFoto.texto()),
        }
        Ok(())
    });
}

/// Resultado da câmera manual: arquivos já no sandbox (`biblioteca/tmp/`)
/// entram na biblioteca copy-in pelo mesmo caminho do import (hash/dedup);
/// o código vira a mensagem honesta de `camera::mensagem_resultado`
/// (sem RAW = JPEG dito na tela, permissão negada = próximo passo).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeCameraResultado<
    'local,
>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    caminhos: JObjectArray<'local, JString<'local>>,
    codigo: JString<'local>,
    detalhe: JString<'local>,
) {
    let _ = env.with_env(|env| -> jni::errors::Result<()> {
        let caminhos = textos(env, &caminhos);
        let codigo = texto_opcional(env, &codigo).unwrap_or_else(|| "cancelado".into());
        let detalhe = texto_opcional(env, &detalhe).unwrap_or_default();
        std::thread::spawn(move || {
            let mut importadas = 0usize;
            let mut ultima: Option<FotoImportada> = None;
            let mut copiadas: Vec<FotoImportada> = Vec::new();
            if !caminhos.is_empty() {
                match dir_biblioteca() {
                    Ok(dir) => {
                        for caminho in &caminhos {
                            let tmp = PathBuf::from(caminho);
                            // Só aceita arquivo dentro do tmp da biblioteca:
                            // caminho de fora não vira import por esta rota.
                            let esperado = dir.join("tmp");
                            if tmp.parent() != Some(esperado.as_path()) {
                                mensagem(ErroBiblioteca::PonteIndisponivel.texto());
                                continue;
                            }
                            let nome = tmp
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Lightforge-foto.jpg".into());
                            let mime = if nome.to_ascii_lowercase().ends_with(".dng") {
                                Some("image/x-adobe-dng")
                            } else {
                                Some("image/jpeg")
                            };
                            match importar_arquivo_temporario(&dir, &tmp, &nome, mime) {
                                Ok(foto) => {
                                    importadas += 1;
                                    ultima = Some(foto.clone());
                                    copiadas.push(foto);
                                }
                                Err(e) => mensagem(e.texto()),
                            }
                        }
                    }
                    Err(e) => mensagem(e.texto()),
                }
            }
            if let Some(foto) = ultima
                && let Ok(mut u) = ULTIMA_FOTO.lock()
            {
                *u = Some(foto);
            }
            // Sucesso parcial já foi dito arquivo a arquivo; o resumo da
            // câmera (DNG/JPEG/sem RAW) fecha a história sem esconder nada.
            if caminhos.is_empty() || importadas > 0 {
                mensagem(crate::camera::mensagem_resultado(&codigo, &detalhe, importadas));
            }
            // Foto da câmera também vai pra grade/editor pelo catálogo.
            if !copiadas.is_empty() {
                enfileirar(EventoPonte::FotosCopiadas(copiadas));
            }
        });
        Ok(())
    });
}
