//! Ponte Rust ↔ Android da biblioteca copy-in (só `target_os = "android"`).
//!
//! O Java (`LightforgeActivity`) só entrega URIs e copia bytes; toda decisão
//! — classificar intent, deduplicar por hash, guarda de GPS, texto pt-BR —
//! mora em [`crate::biblioteca`], testável sem aparelho. Aqui fica o JNI, a
//! fila de eventos para a UI e o trabalho em thread separada (import/export
//! nunca travam a janela, e nenhuma falha termina em silêncio: tudo vira
//! mensagem na fila).

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};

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
// ponte tem de apontar para a viva, não para a primeira que morreu. VM e
// Activity moram no MESMO lock (par consistente, nunca VM de uma geração
// com Activity de outra) e são clonados para fora do lock antes de qualquer
// chamada JNI: segurar o lock durante copiarUri/compartilhar congelava a
// thread da UI (abrir seletor/câmera) atrás de uma cópia longa = tela
// travada/preta e risco de ANR. O `Arc` mantém a Activity antiga viva até a
// chamada em andamento terminar, mesmo se uma nova a substituir.
static PONTE_JNI: Mutex<Option<(JavaVM, Arc<Global<JObject<'static>>>)>> = Mutex::new(None);
static DIR_BIBLIOTECA: Mutex<Option<PathBuf>> = Mutex::new(None);
static FILA: Mutex<Vec<EventoPonte>> = Mutex::new(Vec::new());
static ULTIMA_FOTO: Mutex<Option<FotoImportada>> = Mutex::new(None);
/// Arquivo do último erro (panic): pasta externa do app quando existe
/// (`Android/data/br.ferreira.lightforge/files/ultimo-erro.txt`, visível no
/// gerenciador de arquivos/USB), senão a pasta interna.
static ARQUIVO_ERRO: Mutex<Option<PathBuf>> = Mutex::new(None);
static HOOK_INSTALADO: Once = Once::new();
/// Aviso de queda anterior já dado pelo host (ele lê `lightforge-crash.txt`
/// e mostra o resumo): a ponte arquiva o `ultimo-erro.txt` sem enfileirar
/// uma segunda mensagem da mesma queda. Os dois arquivos coexistem; o
/// aviso na tela é um só.
static AVISO_ERRO_SUPRIMIDO: AtomicBool = AtomicBool::new(false);

/// Chamado pelo host antes de `inicializar` quando ele já vai mostrar o
/// aviso da queda anterior.
pub fn suprimir_aviso_de_erro_anterior() {
    AVISO_ERRO_SUPRIMIDO.store(true, Ordering::SeqCst);
}

/// Trava recuperando de poison: com `panic = "unwind"`, um panic segurando
/// um lock envenena o mutex; sem recuperação, todo uso seguinte falhava em
/// silêncio (mensagem perdida) ou cascateava. O dado aqui é simples
/// (fila/caminho/par JNI) e continua utilizável depois do panic.
fn travar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|envenenado| envenenado.into_inner())
}

fn enfileirar(evento: EventoPonte) {
    travar(&FILA).push(evento);
}

fn mensagem(texto: String) {
    enfileirar(EventoPonte::Mensagem(texto));
}

/// Drena os eventos pendentes (a UI chama a cada frame).
pub fn drenar_eventos() -> Vec<EventoPonte> {
    std::mem::take(&mut *travar(&FILA))
}

/// Última foto importada nesta sessão (alvo rápido dos botões
/// galeria/compartilhar do cartão; a grade mostra todas pelo catálogo).
pub fn ultima_foto() -> Option<FotoImportada> {
    travar(&ULTIMA_FOTO).clone()
}

/// Par (VM, Activity) atual, clonado para fora do lock.
fn jni_atual() -> Option<(JavaVM, Arc<Global<JObject<'static>>>)> {
    travar(&PONTE_JNI).clone()
}

/// Registra/atualiza a Activity viva. Chamado pelo `inicializar` e por todo
/// callback nativo (o `this` do Java é, por definição, a Activity atual):
/// se a Activity for recriada no mesmo processo sem o `android_main` rodar
/// de novo, a ponte passa a apontar para a nova em vez de chamar métodos
/// numa Activity destruída.
fn registrar_activity(vm: JavaVM, activity: Global<JObject<'static>>) {
    *travar(&PONTE_JNI) = Some((vm, Arc::new(activity)));
}

/// Instala (uma vez) o panic hook que grava o último erro em arquivo
/// acessível e aponta o arquivo para `diretorio`. Sem isto, panic no
/// Android some: não há logger inicializado no host e o stderr do app não
/// é visível para o usuário — o crash era tela preta sem nenhuma pista.
/// O hook nunca pode panicar nem travar: só `let _` e escrita direta.
fn instalar_hook_de_panic(diretorio: Option<PathBuf>) {
    if let Some(dir) = diretorio {
        let _ = std::fs::create_dir_all(&dir);
        *travar(&ARQUIVO_ERRO) = Some(dir.join("ultimo-erro.txt"));
    }
    HOOK_INSTALADO.call_once(|| {
        let anterior = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let arquivo = travar(&ARQUIVO_ERRO).clone();
            if let Some(arquivo) = arquivo {
                let quando = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let thread = std::thread::current();
                let nome_thread = thread.name().unwrap_or("(sem nome)");
                let local = info
                    .location()
                    .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                    .unwrap_or_else(|| "(local desconhecido)".into());
                let detalhe = if let Some(texto) = info.payload().downcast_ref::<&str>() {
                    (*texto).to_string()
                } else if let Some(texto) = info.payload().downcast_ref::<String>() {
                    texto.clone()
                } else {
                    "(panic sem mensagem)".into()
                };
                let linha = format!(
                    "Lightforge fechou por erro interno (unix {quando}) thread={nome_thread} local={local} detalhe={detalhe}\n"
                );
                // Teto de tamanho: arquivo de erro não cresce para sempre.
                let grande = std::fs::metadata(&arquivo).is_ok_and(|m| m.len() > 256 * 1024);
                let abertura = if grande {
                    std::fs::File::create(&arquivo)
                } else {
                    std::fs::OpenOptions::new().create(true).append(true).open(&arquivo)
                };
                if let Ok(mut f) = abertura {
                    let _ = f.write_all(linha.as_bytes());
                    let _ = f.flush();
                    let _ = f.sync_all();
                }
            }
            anterior(info);
        }));
    });
}

/// Se a abertura anterior morreu de panic, avisa em pt-BR onde ficou o
/// detalhe e renomeia o arquivo (não repete o aviso a cada abertura; o
/// detalhe continua guardado em `ultimo-erro-visto.txt`).
fn avisar_erro_da_abertura_anterior() {
    let Some(arquivo) = travar(&ARQUIVO_ERRO).clone() else {
        return;
    };
    let Ok(conteudo) = std::fs::read_to_string(&arquivo) else {
        return;
    };
    let Some(ultima_linha) = conteudo.lines().rev().find(|l| !l.trim().is_empty()) else {
        return;
    };
    let visto = arquivo.with_file_name("ultimo-erro-visto.txt");
    let _ = std::fs::rename(&arquivo, &visto);
    if AVISO_ERRO_SUPRIMIDO.load(Ordering::SeqCst) {
        return; // host já avisou desta queda; aqui só arquiva o detalhe
    }
    mensagem(format!(
        "O Lightforge fechou sozinho da última vez por um erro interno. \
         O detalhe ficou guardado em {} para diagnóstico. Último registro: {}",
        visto.display(),
        ultima_linha.chars().take(300).collect::<String>()
    ));
}

/// Roda `trabalho` capturando panic: vira mensagem pt-BR na fila em vez de
/// derrubar o processo. É a fronteira de toda thread de fundo e de todo
/// callback JNI (panic atravessando para o Java é abort do runtime).
fn proteger(nome: &str, trabalho: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(trabalho)).is_err() {
        log::error!("Panic capturado em {nome}; app continua aberto.");
        mensagem(format!(
            "Algo deu errado ao {nome} e a operação foi interrompida para não \
             fechar o app. Tente de novo; se repetir, o detalhe ficou no \
             arquivo ultimo-erro.txt na pasta do Lightforge."
        ));
    }
}

/// Thread de fundo nomeada e protegida. `thread::spawn` puro panica se o
/// sistema recusar a thread (memória) e qualquer panic
/// dentro dela matava o app inteiro — import/export nunca mais fazem isso.
fn spawn_protegido(nome: &'static str, trabalho: impl FnOnce() + Send + 'static) {
    let resultado = std::thread::Builder::new()
        .name(nome.into())
        .spawn(move || proteger(nome, trabalho));
    if resultado.is_err() {
        mensagem(format!(
            "O aparelho não conseguiu iniciar a tarefa de {nome} (memória \
             apertada?). Feche outros apps e tente de novo."
        ));
    }
}

/// Liga a ponte: guarda VM/Activity e a pasta da biblioteca no sandbox.
/// Chamado pelo `android_main` antes de abrir a janela; intents que chegarem
/// antes (share com o app fechado) ficam na fila e são drenados pela UI.
/// Devolve a pasta da biblioteca para o host abrir o catálogo do engine
/// nela (`catalogo::abrir_biblioteca`); `None` = sem sandbox, e a mensagem
/// acionável já foi para a fila.
pub fn inicializar(app: &AndroidApp) -> Option<PathBuf> {
    // Fronteira com o android_main (extern "C"): panic aqui não pode
    // atravessar para o runtime — vira mensagem e abertura sem biblioteca.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inicializar_interno(app))) {
        Ok(retorno) => retorno,
        Err(_) => {
            mensagem(
                "Algo deu errado ao ligar a biblioteca na abertura e ela foi \
                 interrompida para não fechar o app. Feche e abra o Lightforge \
                 de novo; o detalhe ficou no arquivo ultimo-erro.txt."
                    .into(),
            );
            None
        }
    }
}

fn inicializar_interno(app: &AndroidApp) -> Option<PathBuf> {
    // Hook de panic o mais cedo possível nesta frente: pasta externa do app
    // (acessível) quando existe, interna como reserva.
    instalar_hook_de_panic(app.external_data_path().or_else(|| app.internal_data_path()));
    avisar_erro_da_abertura_anterior();
    // SAFETY: ponteiros do android-activity, válidos durante a vida do app;
    // a Activity vira referência global JNI para sobreviver entre threads.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
    let global = vm.attach_current_thread(|env| {
        // SAFETY: activity_as_ptr é a Activity viva do NativeActivity.
        let activity = unsafe { JObject::from_raw(env, activity_raw) };
        let resultado = env.new_global_ref(&activity);
        if resultado.is_err() {
            // Exceção Java pendente não pode ficar na thread: ela estoura
            // na próxima chamada JNI/retorno ao runtime.
            env.exception_clear();
        }
        resultado
    });
    match global {
        Ok(global) => registrar_activity(vm, global),
        Err(erro) => {
            log::error!("Ponte da biblioteca não ligou: {erro}");
            mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        }
    }
    match app.internal_data_path() {
        Some(dir) => {
            let biblioteca = dir.join("biblioteca");
            *travar(&DIR_BIBLIOTECA) = Some(biblioteca.clone());
            let retorno = biblioteca.clone();
            // Abertura: limpa .part órfãos e retoma só a galeria.
            // Compartilhar pendente nunca reabre o chooser sozinho.
            spawn_protegido("retomar exportações pendentes", move || {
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
    travar(&DIR_BIBLIOTECA)
        .clone()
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
    // Clona o par e solta o lock ANTES da chamada: copiarUri/compartilhar
    // podem demorar segundos e não podem congelar a UI atrás do lock.
    let (vm, activity) = jni_atual().ok_or(ErroBiblioteca::PonteIndisponivel)?;
    // As assinaturas são fixas por método; o match mantém o jni_sig! em
    // tempo de compilação sem macro dinâmica. catch_unwind: panic aqui
    // (inclusive reentrância de callback Java) vira erro pt-BR, não crash.
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        vm.attach_current_thread(|env| -> jni::errors::Result<Vec<String>> {
            let leitura = (|| -> jni::errors::Result<Vec<String>> {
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
            if item.is_null() {
                textos.push(String::new());
            } else {
                textos.push(item.mutf8_chars(env)?.to_str().into_owned());
            }
        }
        Ok(textos)
            })();
            if leitura.is_err() {
                // Nunca deixar exceção Java pendente na thread.
                env.exception_clear();
            }
            leitura
        })
    }));
    match resultado {
        Ok(resultado) => resultado.map_err(|erro| {
            log::error!("Chamada {metodo} falhou na ponte: {erro}");
            ErroBiblioteca::PonteIndisponivel
        }),
        Err(_) => {
            log::error!("Panic capturado chamando {metodo} na ponte.");
            Err(ErroBiblioteca::PonteIndisponivel)
        }
    }
}

/// Chama um método `()V` da Activity a partir da thread da UI: lock solto
/// antes da chamada, exceção Java limpa, panic capturado — falha vira
/// mensagem pt-BR, nunca congela nem derruba a janela.
fn chamar_sem_retorno(metodo: &str) {
    proteger("abrir a tela do sistema", || {
        let Some((vm, activity)) = jni_atual() else {
            mensagem(ErroBiblioteca::PonteIndisponivel.texto());
            return;
        };
        let resultado = vm.attach_current_thread(|env| {
            let leitura = (|| -> jni::errors::Result<()> {
                let retorno = match metodo {
                    "abrirCameraManual" => env.call_method(
                        activity.as_obj(),
                        jni_str!("abrirCameraManual"),
                        jni_sig!("()V"),
                        &[],
                    ),
                    "abrirSeletorBackup" => env.call_method(
                        activity.as_obj(),
                        jni_str!("abrirSeletorBackup"),
                        jni_sig!("()V"),
                        &[],
                    ),
                    _ => env.call_method(
                        activity.as_obj(),
                        jni_str!("abrirSeletorFotos"),
                        jni_sig!("()V"),
                        &[],
                    ),
                };
                retorno.map(|_| ())
            })();
            if leitura.is_err() {
                env.exception_clear();
            }
            leitura
        });
        if let Err(erro) = resultado {
            log::error!("{metodo} falhou: {erro}");
            mensagem(ErroBiblioteca::PonteIndisponivel.texto());
        }
    });
}

/// Modal Bem-vindo aberto/fechado: esconde ou devolve o dock Java,
/// que mora numa janela acima da surface e cobria o rodapé do modal
/// (Voltar/Pular/Próximo) com toque atravessando o véu (S8, v9).
/// Falha aqui é só log: toast por causa do dock seria pior que o dock.
pub fn definir_modal_aberto(aberto: bool) {
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some((vm, activity)) = jni_atual() else { return };
        let chamada = vm.attach_current_thread(|env| {
            let leitura = env.call_method(
                activity.as_obj(),
                jni_str!("definirModalAberto"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(aberto)],
            );
            if leitura.is_err() {
                env.exception_clear();
            }
            leitura.map(|_| ())
        });
        if let Err(erro) = chamada {
            log::error!("definirModalAberto({aberto}) falhou: {erro}");
        }
    }));
    if resultado.is_err() {
        log::error!("Panic capturado avisando o modal ao dock Java.");
    }
}

/// UI desenhada apareceu: a fileira Java de reserva sai de cena de
/// vez — Importar/Câmera visíveis são só os do dock egui, nunca duas
/// fileiras sobrepostas (S8 v10). Falha aqui é só log.
pub fn definir_egui_vivo() {
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some((vm, activity)) = jni_atual() else { return };
        let chamada = vm.attach_current_thread(|env| {
            let leitura = env.call_method(
                activity.as_obj(),
                jni_str!("definirEguiVivo"),
                jni_sig!("()V"),
                &[],
            );
            if leitura.is_err() {
                env.exception_clear();
            }
            leitura.map(|_| ())
        });
        if let Err(erro) = chamada {
            log::error!("definirEguiVivo falhou: {erro}");
        }
    }));
    if resultado.is_err() {
        log::error!("Panic capturado avisando egui vivo à reserva Java.");
    }
}

/// Botão "Câmera manual": abre a CameraManualActivity (Camera2/DNG).
/// A permissão CAMERA é pedida lá dentro, só ao abrir; negada volta como
/// mensagem pt-BR pelo callback, nunca crash.
pub fn abrir_camera() {
    chamar_sem_retorno("abrirCameraManual");
}

/// Botão "Importar da galeria": abre o photo picker (sem permissão).
pub fn abrir_seletor() {
    chamar_sem_retorno("abrirSeletorFotos");
}

/// Importa as URIs em thread separada: URI → bytes (Java) → tmp no sandbox →
/// hash/dedup (Rust) → relatório pt-BR. Cada URI conta.
///
/// Rede de segurança (tela preta no aparelho real): quem chama é o callback
/// do picker/share, NÃO o frame do egui drenando a fila — se a UI não
/// desenhar, a cópia copy-in acontece do mesmo jeito e o resumo volta para
/// o diálogo Java (`mostrarResultadoImportacao`). O catálogo/grade continua
/// pelo `FotosCopiadas` quando o host estiver vivo; sem host, a
/// reconciliação da próxima abertura (`listar_originais`) põe na grade.
pub fn importar_uris(uris: Vec<String>) {
    importar_uris_com_falhas(uris, Vec::new());
}

/// Idem, contando no mesmo relatório as falhas de classificação do share
/// intent (nenhuma some atrás do sucesso das boas).
fn importar_uris_com_falhas(uris: Vec<String>, falhas_previas: Vec<ErroBiblioteca>) {
    spawn_protegido("importar fotos", move || {
        importar_e_avisar(uris, falhas_previas);
    });
}

fn importar_e_avisar(uris: Vec<String>, falhas_previas: Vec<ErroBiblioteca>) {
    // Share com o app fechado pode chegar antes de o android_main ligar a
    // ponte (o registrar_callback normalmente já resolveu pasta/Activity).
    // Espera a inicialização em vez de enfileirar para um egui que talvez
    // nunca desenhe.
    let Some(dir) = esperar_dir_biblioteca() else {
        // Último recurso: fila do host (se ele voltar, importa; dedup por
        // hash torna repetir pelo botão seguro) + aviso visível no Java.
        let texto = "Não consegui preparar a biblioteca do Lightforge, então \
                     ainda não guardei a foto. Feche e abra o app de novo e \
                     toque em Importar fotos."
            .to_string();
        enfileirar(EventoPonte::ImportarUris(uris));
        mensagem(texto.clone());
        avisar_java(&texto);
        return;
    };
    let mut relatorio = RelatorioImportacao::default();
    relatorio.falhas.extend(falhas_previas);
    for uri in &uris {
        relatorio.registrar(importar_uma(&dir, uri));
    }
    if let Some(foto) = relatorio.importadas.last() {
        *travar(&ULTIMA_FOTO) = Some(foto.clone());
    }
    // Copiada não é o fim: o host coloca no catálogo (grade/editor) e
    // é ele quem anuncia "já está na grade". Falha da cópia continua
    // nomeada aqui, nenhuma some atrás do sucesso das outras.
    if relatorio.importadas.is_empty() || relatorio.tem_falha() || relatorio.cancelado {
        mensagem(relatorio.resumo());
    }
    let guardadas = relatorio.importadas.len();
    if guardadas > 0 {
        enfileirar(EventoPonte::FotosCopiadas(relatorio.importadas.clone()));
    }
    // Diálogo Java sempre (sucesso também): é o feedback que existe mesmo
    // com a tela do egui preta. "Guardada na biblioteca" é o fato copy-in;
    // grade/catálogo é passo do host e não é prometido aqui.
    let mut texto = relatorio.resumo();
    if guardadas == 1 {
        texto.push_str(" A foto já está guardada na biblioteca do Lightforge.");
    } else if guardadas > 1 {
        texto.push_str(" As fotos já estão guardadas na biblioteca do Lightforge.");
    }
    avisar_java(&texto);
}

/// Espera a pasta da biblioteca existir (inicializar/registrar_callback).
/// No fluxo normal (picker com o app aberto) ela já existe: retorno imediato.
fn esperar_dir_biblioteca() -> Option<PathBuf> {
    for _ in 0..200 {
        if let Ok(dir) = dir_biblioteca() {
            return Some(dir);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    dir_biblioteca().ok()
}

/// Mostra o resumo no diálogo Java da Activity. Se a ponte Java não
/// responder, cai para a fila de mensagens do egui (nunca silêncio).
fn avisar_java(texto: &str) {
    proteger("avisar o resultado da importação", || {
        let Some((vm, activity)) = jni_atual() else {
            mensagem(texto.to_string());
            return;
        };
        let resultado = vm.attach_current_thread(|env| {
            let leitura = (|| -> jni::errors::Result<()> {
                let texto_j = env.new_string(texto)?;
                env.call_method(
                    activity.as_obj(),
                    jni_str!("mostrarResultadoImportacao"),
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[JValue::Object(&texto_j)],
                )?;
                Ok(())
            })();
            if leitura.is_err() {
                env.exception_clear();
            }
            leitura
        });
        if let Err(erro) = resultado {
            log::error!("mostrarResultadoImportacao falhou: {erro}");
            mensagem(texto.to_string());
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

/// Tetos da cópia de compartilhamento (decode inteiro em RAM). 150 MP em
/// RGBA são ~600 MB só de pixels, fora a segunda cópia do `to_srgb8` e o
/// encode: num celular isso é o sistema matando o app (OOM, sem panic e
/// sem mensagem). 60 MP cobre foto de celular/câmera comum com folga;
/// acima disso a recusa é pt-BR acionável, não crash.
const LIMITE_COPIA_BYTES: u64 = 128 * 1024 * 1024;
const LIMITE_COPIA_PIXELS: u64 = 60_000_000;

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
        lightcraft_codecs::DecodeOptions { max_size: None, max_pixels: LIMITE_COPIA_PIXELS },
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
    // Dimensão incoerente com os dados não vira index panic (com abort,
    // derrubava o app): sem rotação, a cópia segue como veio.
    let Some(total) = w.checked_mul(h) else { return };
    if total == 0 || img.data.len() != total {
        return;
    }
    let (nw, nh) = if orientacao >= 5 { (h, w) } else { (w, h) };
    let mut saida = vec![[0u8; 4]; total];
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
    spawn_protegido("exportar/compartilhar foto", move || {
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
    spawn_protegido("exportar backup", || {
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
    chamar_sem_retorno("abrirSeletorBackup");
}

fn restaurar_backup(uri: String) {
    spawn_protegido("restaurar backup", move || {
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
                && !item.is_null()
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

/// Todo callback nativo registra a Activity viva (o `this` do Java) e, se a
/// ponte ainda não ligou — share/atalho com o app fechado chama o callback
/// no `onCreate`, antes do `android_main` inicializar —, descobre as pastas
/// pela própria Activity e instala o hook de panic. Sem isto, o primeiro
/// import a frio caía em "ponte indisponível" e a Activity guardada podia
/// ser uma destruída. Falha aqui nunca quebra o callback: limpa a exceção
/// Java e segue (o `inicializar` registra de novo).
fn registrar_callback<'local>(env: &mut jni::Env<'local>, activity: &JObject<'local>) {
    if activity.is_null() {
        return;
    }
    match (env.get_java_vm(), env.new_global_ref(activity)) {
        (Ok(vm), Ok(global)) => registrar_activity(vm, global),
        _ => env.exception_clear(),
    }
    if travar(&DIR_BIBLIOTECA).is_some() {
        return;
    }
    let caminho = |env: &mut jni::Env<'local>, externo: bool| -> Option<PathBuf> {
        let leitura = (|| -> jni::errors::Result<PathBuf> {
            let arquivo = if externo {
                let nulo = JObject::null();
                env.call_method(
                    activity,
                    jni_str!("getExternalFilesDir"),
                    jni_sig!("(Ljava/lang/String;)Ljava/io/File;"),
                    &[JValue::Object(&nulo)],
                )?
                .l()?
            } else {
                env.call_method(
                    activity,
                    jni_str!("getFilesDir"),
                    jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?
            };
            if arquivo.is_null() {
                return Err(jni::errors::Error::NullPtr("pasta do app nula"));
            }
            let caminho = env
                .call_method(
                    &arquivo,
                    jni_str!("getAbsolutePath"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let caminho = env.cast_local::<JString>(caminho)?;
            Ok(PathBuf::from(caminho.mutf8_chars(env)?.to_str().into_owned()))
        })();
        match leitura {
            Ok(caminho) => Some(caminho),
            Err(_) => {
                env.exception_clear();
                None
            }
        }
    };
    let externa = caminho(env, true);
    if let Some(interna) = caminho(env, false) {
        instalar_hook_de_panic(externa.or_else(|| Some(interna.clone())));
        *travar(&DIR_BIBLIOTECA) = Some(interna.join("biblioteca"));
    }
}

/// Share intent / "Abrir com" (onCreate e onNewIntent do Java).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeIntent<'local>(
    mut env: EnvUnowned<'local>,
    activity: JObject<'local>,
    acao: JString<'local>,
    tipo: JString<'local>,
    uris: JObjectArray<'local, JString<'local>>,
) {
    // Fronteira JNI: panic nunca atravessa para o Java (seria abort do
    // runtime); vira mensagem pt-BR e o app continua aberto.
    proteger("receber retorno do Android", || {
        let _ = env.with_env(|env| -> jni::errors::Result<()> {
            registrar_callback(env, &activity);
        let acao = texto_opcional(env, &acao).unwrap_or_default();
        let tipo = texto_opcional(env, &tipo);
        let uris = textos(env, &uris);
        match classificar_intent_completo(&acao, tipo.as_deref(), &uris) {
            Ok(classificacao) => {
                if classificacao.boas.is_empty() {
                    // Sem foto boa: diálogo Java (visível sem egui) + fila.
                    let texto = if classificacao.falhas.is_empty() {
                        ErroBiblioteca::SemFoto.texto()
                    } else {
                        classificacao
                            .falhas
                            .iter()
                            .map(|f| f.texto())
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    mensagem(texto.clone());
                    avisar_java(&texto);
                } else {
                    // Importa direto na thread da ponte (não espera o egui
                    // drenar fila); falhas de classificação contam no
                    // mesmo relatório/diálogo.
                    importar_uris_com_falhas(classificacao.boas, classificacao.falhas);
                }
            }
            Err(e) => {
                mensagem(e.texto());
                avisar_java(&e.texto());
            }
        }
            Ok(())
        });
    });
}

/// Resultado do photo picker / seletor de documentos.
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeSeletorResultado<
    'local,
>(
    mut env: EnvUnowned<'local>,
    activity: JObject<'local>,
    uris: JObjectArray<'local, JString<'local>>,
    cancelado: jni::sys::jboolean,
) {
    // Fronteira JNI: panic nunca atravessa para o Java (seria abort do
    // runtime); vira mensagem pt-BR e o app continua aberto.
    proteger("receber retorno do Android", || {
        let _ = env.with_env(|env| -> jni::errors::Result<()> {
            registrar_callback(env, &activity);
        if cancelado {
            mensagem(ErroBiblioteca::Cancelado.texto());
            return Ok(());
        }
        let uris = textos(env, &uris);
        if uris.is_empty() {
            mensagem(ErroBiblioteca::SemFoto.texto());
            avisar_java(&ErroBiblioteca::SemFoto.texto());
        } else {
            // Direto na thread da ponte: copy-in + diálogo Java mesmo se o
            // egui nunca desenhar (antes isto esperava a fila ser drenada).
            importar_uris(uris);
        }
            Ok(())
        });
    });
}

/// Avisos assíncronos do Java (permissão da galeria, exportação antiga...).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeMensagem<'local>(
    mut env: EnvUnowned<'local>,
    activity: JObject<'local>,
    codigo: JString<'local>,
    detalhe: JString<'local>,
) {
    // Fronteira JNI: panic nunca atravessa para o Java (seria abort do
    // runtime); vira mensagem pt-BR e o app continua aberto.
    proteger("receber retorno do Android", || {
        let _ = env.with_env(|env| -> jni::errors::Result<()> {
            registrar_callback(env, &activity);
        let codigo = texto_opcional(env, &codigo).unwrap_or_default();
        let detalhe = texto_opcional(env, &detalhe).unwrap_or_default();
        if codigo == "abrir-seletor" {
            abrir_seletor();
        } else if codigo == "permissao-concedida" {
            // Retoma pela fila (cópia segura re-preparada), nunca pelo
            // atalho antigo do Java com o arquivo original.
            spawn_protegido("retomar exportações", processar_fila);
        } else if codigo == "permissao-negada" {
            spawn_protegido("registrar permissão negada", || {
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
    });
}

/// Resultado do seletor de backup (documentos do sistema).
#[unsafe(no_mangle)]
pub extern "system" fn Java_br_ferreira_lightforge_LightforgeActivity_nativeBackupResultado<
    'local,
>(
    mut env: EnvUnowned<'local>,
    activity: JObject<'local>,
    uri: JString<'local>,
    cancelado: jni::sys::jboolean,
) {
    // Fronteira JNI: panic nunca atravessa para o Java (seria abort do
    // runtime); vira mensagem pt-BR e o app continua aberto.
    proteger("receber retorno do Android", || {
        let _ = env.with_env(|env| -> jni::errors::Result<()> {
            registrar_callback(env, &activity);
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
    activity: JObject<'local>,
    caminhos: JObjectArray<'local, JString<'local>>,
    codigo: JString<'local>,
    detalhe: JString<'local>,
) {
    // Fronteira JNI: panic nunca atravessa para o Java (seria abort do
    // runtime); vira mensagem pt-BR e o app continua aberto.
    proteger("receber retorno do Android", || {
        let _ = env.with_env(|env| -> jni::errors::Result<()> {
            registrar_callback(env, &activity);
        let caminhos = textos(env, &caminhos);
        let codigo = texto_opcional(env, &codigo).unwrap_or_else(|| "cancelado".into());
        let detalhe = texto_opcional(env, &detalhe).unwrap_or_default();
        spawn_protegido("importar foto da câmera", move || {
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
            if let Some(foto) = ultima {
                *travar(&ULTIMA_FOTO) = Some(foto);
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
    });
}

/// Ligação explícita dos callbacks Java -> Rust, disparada pelo
/// `System.loadLibrary("lightcraft_android")` no static init da
/// `LightforgeActivity`.
///
/// Por que isto existe (Galaxy A32, v7): o `NativeActivity` do framework
/// abre o `.so` por caminho (dlopen) só para achar o
/// `ANativeActivity_onCreate`; isso NÃO associa a biblioteca ao
/// classloader do app nem chama `JNI_OnLoad`. Sem o `loadLibrary` no
/// Java, os métodos `native` da subclasse não resolviam símbolo nenhum e
/// toda chamada Java -> Rust (picker, share, backup, câmera) morria com
/// `UnsatisfiedLinkError` antes de entrar aqui — egui vivo, importar
/// morto. O `loadLibrary` sozinho já corrige pela busca por nome
/// (`Java_br_ferreira_...`); o `RegisterNatives` abaixo é o reforço: liga
/// nome+assinatura direto no ponteiro, sem depender de símbolo exportado
/// sobreviver a strip/visibilidade em build futuro.
///
/// Contrato de segurança: NUNCA falha o carregamento. Qualquer erro
/// (classe não achada, assinatura desencontrada) limpa a exceção Java,
/// registra no log e devolve `JNI_VERSION_1_6` do mesmo jeito — a busca
/// por nome continua valendo como reserva, e o app abre. Devolver erro
/// aqui derrubaria a inicialização da Activity inteira, que é muito pior
/// que importar quebrado com diagnóstico.
///
/// `FindClass` dentro do `JNI_OnLoad` usa o classloader de quem chamou o
/// `loadLibrary` (regra especial do JNI): como quem chama é a própria
/// `LightforgeActivity`, a classe do app é encontrada.
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(
    vm: *mut jni::sys::JavaVM,
    _reservado: *mut std::ffi::c_void,
) -> jni::sys::jint {
    // SAFETY: ponteiro entregue pela ART ao loadLibrary, válido e não
    // nulo por contrato do JNI_OnLoad. from_raw é idempotente
    // (get_or_init no singleton), então o inicializar pode repetir depois.
    let vm = unsafe { JavaVM::from_raw(vm) };
    let ligou = vm.attach_current_thread(|env| {
        let resultado = (|| -> jni::errors::Result<()> {
            let classe = env.find_class(jni_str!("br/ferreira/lightforge/LightforgeActivity"))?;
            // SAFETY: nome, assinatura e ponteiro conferem um a um com os
            // métodos `native` da LightforgeActivity.java (instância, this
            // = JObject) e com as funções Java_* logo acima; o script
            // packaging/android/verificar-ponte-jni.py confere os três
            // lados (Java, tabela, símbolos do .so) nome a nome.
            unsafe {
                env.register_native_methods(
                    &classe,
                    &[
                        jni::NativeMethod::from_raw_parts(
                            jni_str!("nativeIntent"),
                            jni_str!("(Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;)V"),
                            Java_br_ferreira_lightforge_LightforgeActivity_nativeIntent
                                as *mut std::ffi::c_void,
                        ),
                        jni::NativeMethod::from_raw_parts(
                            jni_str!("nativeSeletorResultado"),
                            jni_str!("([Ljava/lang/String;Z)V"),
                            Java_br_ferreira_lightforge_LightforgeActivity_nativeSeletorResultado
                                as *mut std::ffi::c_void,
                        ),
                        jni::NativeMethod::from_raw_parts(
                            jni_str!("nativeMensagem"),
                            jni_str!("(Ljava/lang/String;Ljava/lang/String;)V"),
                            Java_br_ferreira_lightforge_LightforgeActivity_nativeMensagem
                                as *mut std::ffi::c_void,
                        ),
                        jni::NativeMethod::from_raw_parts(
                            jni_str!("nativeBackupResultado"),
                            jni_str!("(Ljava/lang/String;Z)V"),
                            Java_br_ferreira_lightforge_LightforgeActivity_nativeBackupResultado
                                as *mut std::ffi::c_void,
                        ),
                        jni::NativeMethod::from_raw_parts(
                            jni_str!("nativeCameraResultado"),
                            jni_str!("([Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
                            Java_br_ferreira_lightforge_LightforgeActivity_nativeCameraResultado
                                as *mut std::ffi::c_void,
                        ),
                    ],
                )
            }
        })();
        if resultado.is_err() {
            // Exceção Java pendente ao sair do JNI_OnLoad faria o
            // loadLibrary lançar e a Activity nem nascer. Limpa sempre.
            env.exception_clear();
        }
        resultado
    });
    match ligou {
        Ok(()) => log::info!("Ponte Java->Rust registrada via RegisterNatives (5 callbacks)."),
        Err(erro) => log::error!(
            "RegisterNatives da ponte falhou ({erro}); vale a busca por nome \
             dos símbolos Java_* (loadLibrary já associou a biblioteca)."
        ),
    }
    jni::sys::JNI_VERSION_1_6
}
