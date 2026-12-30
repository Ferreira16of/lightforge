//! Host Android do Lightforge: abre a UI ORIGINAL do LightCraft
//! (`LightcraftApp` + engine) com o arranjo responsivo do
//! `mobile_layout`/`mobile_shell` (folha inferior no retrato, painel
//! lateral na paisagem, barra inferior rotulada, toque ≥48dp, pt-BR).
//! Nada de tela demo: painéis, ordem, controles e nomes são os do
//! original. O host injeta safe area (WindowInsets) e `fontScale`, liga a
//! ponte da biblioteca copy-in e mostra as mensagens dela sobre o app:
//! nenhuma falha de import/export/share some.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use android_activity::AndroidApp;
use lightcraft_ui_egui::mobile_shell::SafeInsets;

// ---------------------------------------------------------------------------
// Registro em arquivo + queda visível (nunca preto silencioso)
//
// Aparelho real 2026-12-28: tela principal preta, só o botão "Câmera manual"
// do host aparecia, e o app caía sem deixar rastro. Dois buracos somavam:
// nenhum logger era instalado (todo `log::` ia pro vazio) e nenhum panic
// era registrado. Aqui: log em `filesDir/lightforge.log` desde a primeira
// linha do `android_main`, hook de panic que grava `lightforge-crash.txt`
// (perfil android é `panic = "unwind"`: o host captura panic da UI e vira
// tela de erro; o que escapar mata o processo, mas deixa o arquivo) e a
// abertura seguinte mostra o erro em pt-BR no cartão de mensagens. A ponte
// grava o mesmo panic em `ultimo-erro.txt` (pasta externa, visível no USB):
// os dois arquivos coexistem, mas o aviso na tela é um só — quando o host
// já vai avisar, a ponte só arquiva o dela. O vigia de tela vazia em `ui()`
// cobre o resto.
// ---------------------------------------------------------------------------

/// Arquivo de log aberto (`filesDir/lightforge.log`), escrito por qualquer
/// thread. `Mutex` simples: volume baixo, e flush a cada linha porque a
/// próxima linha pode ser a última antes de uma queda.
static LOG_ARQUIVO: OnceLock<Mutex<std::fs::File>> = OnceLock::new();
/// Onde fica o relato da última queda, pra abertura seguinte mostrar.
static CRASH_CAMINHO: OnceLock<PathBuf> = OnceLock::new();

struct LoggerArquivo;

impl log::Log for LoggerArquivo {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let segundos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(arquivo) = LOG_ARQUIVO.get()
            && let Ok(mut arquivo) = arquivo.lock()
        {
            let _ = writeln!(
                arquivo,
                "[{segundos}] {} {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
            let _ = arquivo.flush();
        }
    }

    fn flush(&self) {}
}

/// Abre (ou gira, se passou de 2 MiB) `lightforge.log` no `filesDir` e
/// instala o logger. Sem `filesDir` o app segue sem log — mas aí o vigia
/// de tela vazia ainda mostra o erro na tela.
fn instalar_log(dir: Option<&std::path::Path>) {
    let Some(dir) = dir else { return };
    let _ = CRASH_CAMINHO.set(dir.join("lightforge-crash.txt"));
    let caminho = dir.join("lightforge.log");
    if std::fs::metadata(&caminho).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
        let _ = std::fs::rename(&caminho, dir.join("lightforge.log.old"));
    }
    match std::fs::OpenOptions::new().create(true).append(true).open(&caminho) {
        Ok(arquivo) => {
            let _ = LOG_ARQUIVO.set(Mutex::new(arquivo));
            if log::set_logger(&LoggerArquivo).is_ok() {
                log::set_max_level(log::LevelFilter::Info);
            }
        }
        Err(_) => {
            // Sem log em arquivo o app ainda abre; o erro de abertura da
            // janela e o vigia de tela vazia continuam visíveis na tela.
        }
    }
}

/// Grava o relato de uma queda/falha fatal pra próxima abertura mostrar.
/// Também entra no log, se ele estiver aberto.
fn registrar_queda(texto: &str) {
    if let Some(caminho) = CRASH_CAMINHO.get() {
        // flush+sync: com panic=abort o processo morre logo apos o hook;
        // sem sync o relato da queda pode nao chegar ao disco.
        if let Ok(mut arquivo) = std::fs::File::create(caminho) {
            use std::io::Write as _;
            let _ = arquivo.write_all(texto.as_bytes());
            let _ = arquivo.flush();
            let _ = arquivo.sync_all();
        }
    }
    if let Some(arquivo) = LOG_ARQUIVO.get()
        && let Ok(mut arquivo) = arquivo.lock()
    {
        let _ = writeln!(arquivo, "QUEDA: {texto}");
        let _ = arquivo.flush();
        let _ = arquivo.sync_all();
    }
}

/// Hook de panic: mensagem, lugar e backtrace vão pro log e pro arquivo de
/// queda ANTES do abort do perfil android. Sem isto, "crash toda hora" não
/// deixa nenhuma evidência no aparelho.
fn instalar_hook_de_panic() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mensagem = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "erro interno sem mensagem".to_string());
        let lugar = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "lugar desconhecido".to_string());
        let backtrace = std::backtrace::Backtrace::force_capture();
        registrar_queda(&format!(
            "{mensagem}\nEm {lugar}\n{backtrace}"
        ));
        anterior(info);
    }));
}

/// Mensagem de um panic capturado (`catch_unwind`), pra tela de erro.
fn texto_do_panic(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "erro interno sem mensagem".to_string())
}

/// Relato da queda anterior, se houver: vira mensagem pt-BR na abertura e
/// o arquivo sai (mostrar uma vez, não assombrar toda abertura).
fn queda_anterior() -> Option<String> {
    let caminho = CRASH_CAMINHO.get()?;
    let texto = std::fs::read_to_string(caminho).ok()?;
    let _ = std::fs::remove_file(caminho);
    let resumo: String = texto.chars().take(600).collect();
    Some(format!(
        "Da última vez o Lightforge fechou com erro: {resumo}\n\
         O registro completo está em lightforge.log e ultimo-erro.txt, \
         na pasta do app."
    ))
}

/// Ponto de entrada chamado pelo NativeActivity.
///
/// # Safety
/// Chamado uma única vez pelo runtime Android com um `AndroidApp` válido;
/// o nome precisa ser exatamente `android_main` para o android-activity.
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: AndroidApp) {
    // Log em arquivo e hook de panic ANTES de qualquer outra coisa: se o
    // app cair daqui pra frente, sobra evidência no aparelho.
    instalar_log(app.internal_data_path().as_deref());
    instalar_hook_de_panic();
    log::info!(
        "Lightforge abrindo (versao {}); log em filesDir/lightforge.log",
        env!("CARGO_PKG_VERSION")
    );
    let queda = queda_anterior();
    // pt-BR por padrao na primeira abertura, independente do idioma do
    // sistema; a escolha do usuario nas configuracoes persiste e vence.
    lightcraft_ui_egui::i18n::set_default_language(lightcraft_ui_egui::i18n::Locale::PtBr);
    registrar_orcamento_do_aparelho(&app);
    // Safe area + escala de fonte do sistema, lidas antes da janela e
    // injetadas na shell no primeiro frame.
    let (insets, font_scale) = ler_insets_e_fonte(&app);
    if queda.is_some() {
        // Um aviso só por queda: o host mostra o resumo acima; a ponte
        // arquiva o ultimo-erro.txt sem enfileirar segunda mensagem.
        crate::ponte_android::suprimir_aviso_de_erro_anterior();
    }
    // Biblioteca copy-in: liga a ponte com a LightforgeActivity (picker,
    // share intent, MediaStore) antes da janela; intents que chegaram com
    // o app fechado ja estao na fila da ponte.
    let dir_biblioteca = crate::ponte_android::inicializar(&app);
    // Botao Importar original da UI abre o photo picker do Android (sem
    // permissao ampla); a foto volta pela ponte e entra no catalogo.
    lightcraft_ui_egui::mobile_shell::set_gallery_import_hook(
        crate::ponte_android::abrir_seletor,
    );
    // O botão Câmera manual do dock de ações abre a CameraManualActivity
    // (Camera2/DNG, fallback JPEG honesto) pela ponte.
    lightcraft_ui_egui::mobile_shell::set_camera_hook(crate::ponte_android::abrir_camera);
    // Exportar (v18): o engine renderiza a foto EDITADA e os bytes
    // prontos atravessam pra ponte salvar na galeria/compartilhar.
    lightcraft_ui_egui::mobile_shell::set_export_hook(
        crate::ponte_android::entregar_exportada,
    );
    // Renderizador: sonda ANTES da janela, Vulkan primeiro e GLES de
    // reserva de verdade (renderizador.rs). Antes o host só declarava
    // `VULKAN | GL` e o egui-wgpu escolhia um adaptador só — no Galaxy
    // S8/Android 9 (Mali-G71, Vulkan 1.0) o device/pipeline falhava nesse
    // adaptador, o GLES compilado no binário nunca era tentado e o app
    // fechava calado (tela preta, 2026-12-28). Agora cada adaptador cria
    // device + pipeline de verdade até um funcionar; o que funcionar vai
    // pronto pro eframe (`WgpuSetup::Existing`, igual ao probe do desktop
    // em window_gpu.rs). Glow não entra: exigiria feature nova (glutin) e
    // o wgpu/GLES já cobre o fallback.
    let app_para_erro = app.clone();
    let mut wgpu_options = eframe::NativeOptions::default().wgpu_options;
    match sondar_renderizador() {
        Ok(pronto) => {
            wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::Existing(pronto);
        }
        Err(texto) => {
            // Nenhum renderizador: sem janela não há egui pra mostrar o
            // erro, então quem mostra é o diálogo Java (não depende de
            // GPU) — nunca fechar calado nem preto mudo.
            log::error!("Nenhum renderizador abriu: {texto}");
            registrar_queda(&texto);
            mostrar_erro_fatal(&app_para_erro, &texto);
            return;
        }
    }
    let options = eframe::NativeOptions {
        android_app: Some(app),
        wgpu_options,
        ..Default::default()
    };
    if let Err(erro) = eframe::run_native(
        "Lightforge",
        options,
        Box::new(move |cc| {
            lightcraft_ui_egui::theme::install_fonts(&cc.egui_ctx);
            log::info!("Janela criada; montando a tela principal.");
            let mut app_host = LightforgeApp::new(insets, font_scale, dir_biblioteca, queda);
            // O runtime do framework (plugin de pass do egui) e quem fecha
            // cada pass do overlay modal: sem ele os hooks de begin/end
            // nunca rodam, a camada do dialogo Bem-vindo nunca assenta
            // (aparece/some entre quadros, o veu fica, Pular nao fecha de
            // vez e o tour volta — A32 e Pixel 8, v8). Desktop e web
            // instalam antes do primeiro quadro
            // (apps/lightcraft/src/main.rs, apps/lightcraft-web/src/web.rs);
            // o host Android era o unico que nao instalava. Falha aqui nao
            // vira tela preta: vira a tela de erro pt-BR do host.
            if let Err(erro) = app_host.app.try_install_framework(&cc.egui_ctx) {
                log::error!("Nao consegui instalar o runtime da interface: {erro}");
                registrar_queda(&format!(
                    "Não consegui preparar a interface do Lightforge ({erro})."
                ));
                app_host.erro_fatal = Some(format!(
                    "Não consegui preparar a interface ({erro})."
                ));
            } else {
                log::info!("Runtime da interface instalado (overlay modal com hooks de pass).");
            }
            Ok(Box::new(app_host))
        }),
    ) {
        // Sem janela não há egui pra desenhar a tela de erro: o relato
        // vai pro log/arquivo de queda E pro diálogo Java agora, em
        // pt-BR acionável — a próxima abertura mostrar não basta quando
        // toda abertura morre no mesmo lugar (S8/Android 9).
        let texto = format!(
            "Não consegui abrir a janela do Lightforge ({erro}). \
             Suas fotos estão salvas. Reinicie o aparelho e abra de novo; \
             se continuar, atualize o Android nas configurações do aparelho. \
             O registro completo está em lightforge.log, na pasta do app."
        );
        log::error!("Nao consegui abrir a janela do Lightforge: {erro}");
        registrar_queda(&texto);
        mostrar_erro_fatal(&app_para_erro, &texto);
    }
}

struct LightforgeApp {
    /// A UI original do LightCraft, ligada no engine.
    app: lightcraft_ui_egui::LightcraftApp,
    /// Mensagens da biblioteca (sucesso/duplicado/erro acionavel), mais
    /// recentes por ultimo. Nenhuma falha de import/export/share some.
    mensagens: Vec<String>,
    insets: SafeInsets,
    font_scale: f32,
    /// Insets/fontScale ja injetados na shell (uma vez, no primeiro frame).
    aplicado: bool,
    /// Pasta da biblioteca copy-in no sandbox (catalogo mora dentro).
    dir_biblioteca: Option<std::path::PathBuf>,
    /// Catalogo persistente abriu? Sem ele, importar nao finge que salvou.
    catalogo_ok: bool,
    /// Leva entrando no catalogo agora (worker + commit por frame).
    importacao: Option<crate::catalogo::ImportacaoCatalogo>,
    /// Levas esperando: (caminhos no sandbox, silencioso se nada novo).
    fila_catalogo: std::collections::VecDeque<(Vec<std::path::PathBuf>, bool)>,
    /// Quando a janela abriu (vigia de tela vazia).
    abertura: std::time::Instant,
    /// A UI original já desenhou algo? Enquanto não, o host mostra
    /// "Abrindo…" e, se demorar, o erro em pt-BR — nunca preto mudo.
    ui_apareceu: bool,
    /// `logic()` já rodou? (log uma vez; é ele que destrava a UI)
    logic_rodou: bool,
    /// Panic capturado na lógica/desenho da UI original: vira tela de
    /// erro pt-BR com "Tentar de novo", não crash nem preto. Enquanto
    /// presente, a UI original não roda (sem laço de panic por quadro).
    erro_fatal: Option<String>,
    /// Dedo primário entre frames (normalização de toque cancelado).
    dedo_primario: Option<egui::TouchId>,
    /// Quantos lotes de toque ainda vão pro log (evidência do aparelho
    /// real sem inundar o arquivo: os primeiros toques contam a história).
    toque_log_restante: u32,
    /// Marcador "tour visto" no sandbox. O host Android nao carrega/salva
    /// o ui.json do desktop, entao sem isto `seen_version` nascia None em
    /// toda abertura e o Bem-vindo (com o veu cinza do dialogo) voltava
    /// SEMPRE — a tela escurecida do A32 na v7. Lido na abertura, gravado
    /// quando a UI registra que o dialogo foi apresentado.
    tour_marcador: Option<std::path::PathBuf>,
    tour_gravado: bool,
    /// Último estado do modal Bem-vindo avisado ao dock Java (None =
    /// nunca avisado): o dock some enquanto o modal está aberto.
    modal_dock_notificado: Option<bool>,
    /// Cartão "Última foto" (v13): id (caminho) da foto já dispensada
    /// ou já vista fora da grade. Sem isto o cartão era fixo para
    /// sempre (ultima_foto nunca limpa) cobrindo editor/painel, e o
    /// Entendi só limpava as mensagens (lab S8 v12).
    cartao_foto_dispensada: Option<String>,
    /// Última view vista: navegar para fora da grade dispensa o cartão.
    cartao_ultima_view: Option<lightcraft_ui_egui::state::ViewMode>,
}

impl LightforgeApp {
    fn new(
        insets: SafeInsets,
        font_scale: f32,
        dir_biblioteca: Option<std::path::PathBuf>,
        queda_anterior: Option<String>,
    ) -> Self {
        let mut session = lightcraft_engine::Session::new()
            .with_fs()
            .with_system_clock();
        // Queda da abertura anterior aparece de cara, em pt-BR.
        let mut mensagens: Vec<String> = queda_anterior.into_iter().collect();
        let mut catalogo_ok = false;
        let mut fila_catalogo = std::collections::VecDeque::new();
        if let Some(dir) = &dir_biblioteca {
            // Biblioteca persistente no sandbox, sem foto demo: a grade
            // mostra as fotos do usuario, e so elas.
            match crate::catalogo::abrir_biblioteca(&mut session, dir) {
                Ok(fotos) => {
                    catalogo_ok = true;
                    log::info!("Catalogo aberto: {fotos} foto(s) na biblioteca.");
                    // Reconciliacao: original copiado que ainda nao esta
                    // no catalogo (import antigo, backup, processo morto
                    // no meio) entra na grade; duplicada nao duplica.
                    let originais = crate::biblioteca::listar_originais(dir);
                    if !originais.is_empty() {
                        fila_catalogo.push_back((originais, true));
                    }
                }
                Err(texto) => mensagens.push(texto),
            }
        }
        let mut app = lightcraft_ui_egui::LightcraftApp::new(
            session,
            lightcraft_ui_egui::Services::default(),
        );
        app.ui.language = lightcraft_ui_egui::i18n::Locale::PtBr;
        // Exportar no celular é o formulário mobile simples (preset +
        // galeria/compartilhar), nunca pasta/caminho do desktop.
        app.export_mobile = true;
        // Biblioteca vazia abre na GRADE (estado vazio original único, com
        // Importar fotos), igual ao desktop/snapshot. Sem isto o host abria
        // no Detail: estado vazio no topo + filmstrip "No photos" + folha
        // Ferramentas vazia embaixo — a mesma mensagem três vezes (A32, v7).
        // Com fotos no catalogo, nada muda; a reconciliacao da fila, se
        // trouxer foto, ja poe a grade em foco ao terminar.
        lightcraft_ui_egui::panels::empty_library::open_on_empty_library(&mut app);
        // Tour visto: sem ui.json no Android, o marcador no sandbox e o
        // que impede o Bem-vindo + veu de voltar em toda abertura (v7).
        let tour_marcador = dir_biblioteca.as_ref().map(|dir| dir.join("tour-visto.txt"));
        let mut tour_gravado = false;
        if let Some(marcador) = &tour_marcador
            && let Ok(visto) = std::fs::read_to_string(marcador)
            && !visto.trim().is_empty()
        {
            app.ui.seen_version = Some(visto.trim().to_string());
            tour_gravado = true;
        }
        Self {
            app,
            mensagens,
            insets,
            font_scale,
            aplicado: false,
            dir_biblioteca,
            catalogo_ok,
            importacao: None,
            fila_catalogo,
            abertura: std::time::Instant::now(),
            ui_apareceu: false,
            logic_rodou: false,
            erro_fatal: None,
            dedo_primario: None,
            toque_log_restante: 40,
            tour_marcador,
            tour_gravado,
            modal_dock_notificado: None,
            cartao_foto_dispensada: None,
            cartao_ultima_view: None,
        }
    }

    /// Poe caminhos do sandbox na fila do catalogo (ou avisa, acionavel,
    /// se o catalogo nao abriu — foto copiada nao some em silencio).
    fn enfileirar_catalogo(&mut self, caminhos: Vec<std::path::PathBuf>, silencioso: bool) {
        if caminhos.is_empty() {
            return;
        }
        if !self.catalogo_ok {
            self.mensagens.push(
                "A foto foi copiada para o Lightforge, mas a biblioteca nao abriu, \
                 entao ela ainda nao esta na grade. Feche e abra o app de novo; \
                 ela entra sozinha na abertura."
                    .to_string(),
            );
            return;
        }
        self.fila_catalogo.push_back((caminhos, silencioso));
    }
}

impl eframe::App for LightforgeApp {
    /// A passada de lógica do eframe, ANTES do desenho — igual aos hosts
    /// desktop e web. É aqui que `LightcraftApp::logic` instala as fontes
    /// e marca `fonts_ready`; sem esta chamada `LightcraftApp::ui` volta
    /// cedo em todo quadro e a tela fica preta, só com o que o host
    /// desenha por cima (foi o defeito do aparelho real em 2026-12-28:
    /// preto + botão "Câmera manual"). Nunca remover.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.erro_fatal.is_some() {
            return; // tela de erro no comando; sem laço de panic
        }
        if !self.logic_rodou {
            self.logic_rodou = true;
            log::info!("Primeira passada de logica (fontes/tema da UI original).");
        }
        // Perfil android agora é panic=unwind: panic da UI original vira
        // tela de erro pt-BR, não processo morto.
        let app = &mut self.app;
        if let Err(payload) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.logic(ctx)))
        {
            let texto = texto_do_panic(&*payload);
            log::error!("Panic na logica da UI original: {texto}");
            registrar_queda(&format!("Panic na lógica da tela principal: {texto}"));
            self.erro_fatal = Some(texto);
            ctx.request_repaint();
        }
    }

    /// Entrada crua passa pelo gancho da UI original antes do egui
    /// processar, igual desktop/web (barreiras de modal, entrada sintética).
    /// Antes dele, o toque Android é normalizado (cancelamento solta o
    /// botão que o egui-winit deixa preso; dedo sem press/release emulado
    /// ganha os dois) e os primeiros lotes vão pro log: no aparelho real,
    /// "nenhum botão funciona" tem que deixar evidência — sem linha de
    /// toque no log, o dedo nunca chegou ao Rust (janela/Java); com
    /// posição fora da tela, é escala; com posição certa, é modal/egui.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let injetados =
            lightcraft_ui_egui::mobile_shell::normalizar_toque(raw, &mut self.dedo_primario);
        // v17: sem orçamento de log, nem monta as strings (arrasto liso)
        let toque: Vec<String> = if self.toque_log_restante == 0 { Vec::new() } else { raw
            .events
            .iter()
            .filter_map(|evento| match evento {
                egui::Event::Touch { phase, pos, .. } => {
                    Some(format!("Touch({phase:?} {:.0},{:.0})", pos.x, pos.y))
                }
                egui::Event::PointerButton { pos, pressed, .. } => Some(format!(
                    "PointerButton({} {:.0},{:.0})",
                    if *pressed { "down" } else { "up" },
                    pos.x,
                    pos.y
                )),
                egui::Event::PointerGone => Some("PointerGone".to_string()),
                _ => None,
            })
            .collect() };
        if !toque.is_empty() && self.toque_log_restante > 0 {
            self.toque_log_restante -= 1;
            let tela = ctx.content_rect();
            log::info!(
                "Toque: {} (injetados {}, tela {:.0}x{:.0} pontos, ppp {:.2}, zoom {:.2})",
                toque.join(" "),
                injetados,
                tela.width(),
                tela.height(),
                ctx.pixels_per_point(),
                ctx.zoom_factor()
            );
        }
        self.app.raw_input_hook(ctx, raw);
    }

    /// Fundo da forja (#050507), nunca preto puro de janela vazia.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::from_rgb(0x05, 0x05, 0x07).to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        log::info!("Lightforge fechando (on_exit).");
        self.app.finish_background_file_work_at_exit();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.aplicado {
            self.aplicado = true;
            lightcraft_ui_egui::mobile_shell::set_font_scale(ui.ctx(), self.font_scale);
            // fontScale do sistema vira o zoom da UI, preso numa faixa sã:
            // zoom zerado ou gigante esconderia a tela inteira.
            let zoom = lightcraft_ui_egui::mobile_shell::font_scale(ui.ctx());
            let zoom = if zoom.is_finite() { zoom.clamp(0.85, 1.3) } else { 1.0 };
            ui.ctx().set_zoom_factor(zoom);
            // Insets vêm em dp físicos; ponto egui com zoom vale zoom dp,
            // então a safe area em pontos é dp/zoom — sem isso, fontScale
            // diferente de 1 desloca a área útil (e os alvos de toque com
            // ela) em relação às barras do sistema.
            let insets_pontos = SafeInsets {
                top: self.insets.top / zoom,
                bottom: self.insets.bottom / zoom,
                left: self.insets.left / zoom,
                right: self.insets.right / zoom,
            };
            lightcraft_ui_egui::mobile_shell::set_safe_insets(ui.ctx(), insets_pontos);
            let tela = ui.ctx().content_rect();
            log::info!(
                "Primeiro quadro: tela {:.0}x{:.0} pontos (min {:.0},{:.0}), ppp {:.2}, ppp nativo {:?}, zoom {:.2}, insets dp topo {:.0} baixo {:.0}",
                tela.width(),
                tela.height(),
                tela.min.x,
                tela.min.y,
                ui.ctx().pixels_per_point(),
                ui.ctx().native_pixels_per_point(),
                zoom,
                self.insets.top,
                self.insets.bottom
            );
        }
        for evento in crate::ponte_android::drenar_eventos() {
            match evento {
                crate::ponte_android::EventoPonte::ImportarUris(uris) => {
                    self.mensagens.push(format!("Importando {} foto(s)...", uris.len()));
                    crate::ponte_android::importar_uris(uris);
                }
                crate::ponte_android::EventoPonte::FotosCopiadas(fotos) => {
                    let caminhos = fotos.into_iter().map(|f| f.caminho).collect();
                    self.enfileirar_catalogo(caminhos, false);
                }
                crate::ponte_android::EventoPonte::ReconciliarCatalogo => {
                    if let Some(dir) = &self.dir_biblioteca {
                        let originais = crate::biblioteca::listar_originais(dir);
                        self.enfileirar_catalogo(originais, false);
                    }
                }
                crate::ponte_android::EventoPonte::Mensagem(texto) => {
                    // Toast: aparece também no editor (ex.: "foto editada
                    // salva na galeria"), não só no cartão da grade.
                    self.app.toast_for(ui.ctx(), texto, 6.0);
                }
            }
        }
        // Catalogo: uma leva por vez, commit em lotes por frame (worker
        // le os arquivos; a janela nunca congela importando).
        if self.importacao.is_none()
            && let Some((caminhos, silencioso)) = self.fila_catalogo.pop_front()
        {
            if !silencioso {
                self.mensagens
                    .push(format!("Colocando {} foto(s) na grade...", caminhos.len()));
            }
            let ctx = ui.ctx().clone();
            match crate::catalogo::ImportacaoCatalogo::comecar(
                &mut self.app.session,
                caminhos,
                silencioso,
                move || ctx.request_repaint(),
            ) {
                Ok(importacao) => self.importacao = Some(importacao),
                Err(texto) => self.mensagens.push(texto),
            }
        }
        let terminou = match &mut self.importacao {
            Some(importacao) => {
                let silencioso = importacao.silencioso_se_nada_novo;
                importacao
                    .avancar(&mut self.app.session)
                    .map(|resumo| (resumo, silencioso))
            }
            None => None,
        };
        if let Some((resumo, silencioso)) = terminou {
            self.importacao = None;
            if let Some(texto) = resumo.mensagem(silencioso) {
                self.mensagens.push(texto);
            }
            if resumo.importadas + resumo.restauradas > 0 {
                // Foto nova aparece na grade original, primeira ja
                // selecionada: tocar abre no editor original.
                self.app.ui.view = lightcraft_ui_egui::state::ViewMode::PhotoGrid;
            }
        }
        // Poll da fila da ponte/catalogo: rapido SO com trabalho pendente.
        // O request_repaint_after(250ms) incondicional redesenhava e
        // apresentava a surface wgpu 4x/s mesmo parado — em GPU fraca
        // (Mali do A32) cada present ocioso sob a janela da barra Java e
        // um candidato a flicker/veu piscando (v7). Parado, um heartbeat
        // lento basta: evento da ponte (picker/share) chega junto com
        // resume/foco, que ja gera frame; o heartbeat so limita o atraso
        // de um evento solto a ~2s. Animacao/evento da UI original pede
        // repaint por conta propria, como no desktop.
        let trabalho_pendente =
            self.importacao.is_some() || !self.fila_catalogo.is_empty() || !self.ui_apareceu;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(
            if trabalho_pendente { 250 } else { 2_000 },
        ));
        // Erro fatal capturado: tela de erro pt-BR no lugar da UI, com
        // caminho de volta. Nunca preto, nunca crash em laço.
        if let Some(erro) = self.erro_fatal.clone() {
            let mut tentar_de_novo = false;
            egui::Area::new(egui::Id::unique("lightforge-erro-fatal"))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(0x17, 0x17, 0x1D))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0xFF, 0x6A, 0x00)))
                        .corner_radius(16.0)
                        .inner_margin(20.0)
                        .show(ui, |ui| {
                            ui.set_max_width(340.0);
                            ui.label(
                                egui::RichText::new("Lightforge tropeçou")
                                    .size(22.0)
                                    .color(egui::Color32::from_rgb(0xFF, 0xB3, 0x00)),
                            );
                            ui.label(format!(
                                "A tela principal deu erro: {erro}\n\
                                 Suas fotos estão salvas. Toque em Tentar de novo; \
                                 se repetir, feche e abra o app. O registro está em \
                                 lightforge.log, na pasta do app."
                            ));
                            if ui
                                .add_sized([180.0, 56.0], egui::Button::new("Tentar de novo"))
                                .clicked()
                            {
                                tentar_de_novo = true;
                            }
                        });
                });
            if tentar_de_novo {
                log::info!("Usuario pediu tentar de novo apos erro fatal.");
                self.erro_fatal = None;
                ui.ctx().request_repaint();
            }
            return;
        }
        // A UI original na janela toda; o arranjo responsivo (folha, barra
        // inferior, painel lateral) sai do mobile_layout dentro dela.
        // Panic no desenho vira a tela de erro acima no quadro seguinte.
        {
            let app = &mut self.app;
            if let Err(payload) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.ui(ui)))
            {
                let texto = texto_do_panic(&*payload);
                log::error!("Panic no desenho da UI original: {texto}");
                registrar_queda(&format!("Panic no desenho da tela principal: {texto}"));
                self.erro_fatal = Some(texto);
                ui.ctx().request_repaint();
                return;
            }
        }
        // Dock Java fora do caminho do modal: avisa só na mudança
        // (abriu/fechou), em qualquer altura de tela.
        let modal_aberto = matches!(
            self.app.ui.dialog,
            Some(lightcraft_ui_egui::state::Dialog::Welcome { .. })
        );
        if self.modal_dock_notificado != Some(modal_aberto) {
            self.modal_dock_notificado = Some(modal_aberto);
            crate::ponte_android::definir_modal_aberto(modal_aberto);
        }
        // Tour apresentado nesta abertura: grava o marcador pra proxima
        // abertura nao trazer o Bem-vindo + veu de novo (sem ui.json aqui).
        if !self.tour_gravado
            && let (Some(marcador), Some(visto)) = (&self.tour_marcador, &self.app.ui.seen_version)
        {
            match std::fs::write(marcador, visto) {
                Ok(()) => self.tour_gravado = true,
                Err(erro) => {
                    log::warn!("Nao gravei o marcador do tour ({erro}); ele pode voltar na proxima abertura.");
                    self.tour_gravado = true; // nao tentar de novo a cada frame
                }
            }
        }
        // Vigia de tela vazia: enquanto a UI original não desenhou nada,
        // o host mostra o que está acontecendo. Passados 8 segundos sem
        // UI, vira erro acionável em pt-BR com o diagnóstico — tela preta
        // silenciosa nunca mais.
        if !self.ui_apareceu && !self.app.widgets.is_empty() {
            self.ui_apareceu = true;
            // Dock desenhado é o único: reserva Java fora (S8 v10).
            crate::ponte_android::definir_egui_vivo();
            log::info!(
                "Tela principal desenhada ({} elementos) apos {:?}.",
                self.app.widgets.len(),
                self.abertura.elapsed()
            );
        }
        if !self.ui_apareceu {
            let espera = self.abertura.elapsed();
            let tela = ui.ctx().content_rect();
            egui::Area::new(egui::Id::unique("lightforge-abrindo"))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(0x17, 0x17, 0x1D))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0xFF, 0x6A, 0x00)))
                        .corner_radius(16.0)
                        .inner_margin(20.0)
                        .show(ui, |ui| {
                            ui.set_max_width(340.0);
                            ui.label(
                                egui::RichText::new("Lightforge")
                                    .size(24.0)
                                    .color(egui::Color32::from_rgb(0xFF, 0xB3, 0x00)),
                            );
                            if espera < std::time::Duration::from_secs(8) {
                                ui.label("Abrindo suas fotos…");
                                ui.ctx().request_repaint();
                            } else {
                                ui.label(
                                    "A tela principal não abriu. Feche o app e abra de novo; \
                                     se continuar, reinicie o aparelho.",
                                );
                                ui.label(format!(
                                    "Diagnóstico: tela {}x{} pontos, {} segundos esperando. \
                                     O registro está em lightforge.log, na pasta do app.",
                                    tela.width() as i32,
                                    tela.height() as i32,
                                    espera.as_secs()
                                ));
                            }
                        });
                });
        }
        // Importar fotos + Câmera manual moram no dock de ações da
        // shell egui (altura reservada acima da navegação inferior,
        // `show_action_dock`) — fileira única; a reserva Java só entra
        // se o egui nunca desenhar. Os botões flutuantes duplicavam o
        // dock e liam como remendo sobre a tela (v8, reprovado no A32).
        // Cartão da biblioteca (v13): última foto com salvar/compartilhar
        // e mensagens recentes — SÓ na grade, dispensável (Fechar,
        // Entendi ou arrastar) e some ao navegar. Na v12 ele era fixo
        // sobre editor/biblioteca cobrindo o painel: ultima_foto nunca
        // limpa e o Entendi só limpava as mensagens (lab S8).
        let ultima = crate::ponte_android::ultima_foto();
        let view_atual = self.app.ui.view;
        if self.cartao_ultima_view != Some(view_atual) {
            if self.cartao_ultima_view.is_some() && !view_atual.is_grid() {
                if let Some(foto) = &ultima {
                    self.cartao_foto_dispensada = Some(foto.hash.clone());
                }
            }
            self.cartao_ultima_view = Some(view_atual);
        }
        let foto_no_cartao = ultima
            .as_ref()
            .filter(|foto| self.cartao_foto_dispensada.as_deref() != Some(foto.hash.as_str()));
        let mostrar_cartao =
            view_atual.is_grid() && (foto_no_cartao.is_some() || !self.mensagens.is_empty());
        if mostrar_cartao {
            let mut dispensar = false;
            let insets = lightcraft_ui_egui::mobile_shell::safe_insets(ui.ctx());
            let plan = lightcraft_ui_egui::mobile_shell::plan_for(ui.ctx());
            let nav_h = if plan.bottom_nav_visible { plan.bottom_nav_height_dp.max(56.0) } else { 0.0 };
            let dock_h = lightcraft_ui_egui::mobile_shell::action_dock_height(ui.ctx());
            egui::Area::new(egui::Id::new("lightforge-biblioteca-cartao"))
                .anchor(
                    egui::Align2::LEFT_BOTTOM,
                    egui::vec2(12.0 + insets.left, -12.0 - nav_h - dock_h - insets.bottom),
                )
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(0x17, 0x17, 0x1D))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2A, 0x2A, 0x32)))
                        .corner_radius(16.0)
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.set_max_width(340.0);
                            // Arrastar o cartão dispensa (alça no topo).
                            let alca = ui.allocate_response(
                                egui::vec2(ui.available_width(), 24.0),
                                egui::Sense::drag(),
                            );
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(alca.rect.center(), egui::vec2(48.0, 5.0)),
                                3.0,
                                egui::Color32::from_rgb(0x55, 0x55, 0x60),
                            );
                            if alca.dragged() && alca.drag_delta().length() > 24.0 {
                                dispensar = true;
                            }
                            if let Some(foto) = foto_no_cartao {
                                ui.horizontal(|ui| {
                                    ui.label(format!("Última foto: {}", foto.nome_original));
                                    if ui.add_sized([48.0, 48.0], egui::Button::new("✕")).clicked() {
                                        dispensar = true;
                                    }
                                });
                                // v18: um caminho só, o formulário novo —
                                // seleciona esta foto no catálogo e abre
                                // Exportar (galeria/compartilhar lá dentro,
                                // com os ajustes). Salvar o original sem
                                // ajuste, como antes, não existe mais.
                                if ui
                                    .add_sized([280.0, 52.0], egui::Button::new("Exportar foto editada"))
                                    .clicked()
                                {
                                    let caminho = foto.caminho.to_string_lossy().into_owned();
                                    let id = self.app.session.catalog.photos().find_map(|p| {
                                        match &p.source {
                                            lightcraft_catalog::Source::File { path }
                                                if *path == caminho =>
                                            {
                                                Some(p.id)
                                            }
                                            _ => None,
                                        }
                                    });
                                    match id {
                                        Some(id) => {
                                            self.app.session.selection =
                                                lightcraft_engine::Selection::single(id);
                                            if let Err(e) = self.app.run(
                                                "dialog.export",
                                                serde_json::json!({}),
                                            ) {
                                                self.mensagens.push(e);
                                            }
                                        }
                                        None => self.mensagens.push(
                                            "Essa foto ainda está entrando na biblioteca.                                              Espera ela aparecer na grade e toca em Exportar."
                                                .to_string(),
                                        ),
                                    }
                                }
                            }
                            for mensagem in self.mensagens.iter().rev().take(10) {
                                ui.label(mensagem);
                            }
                            if ui.add_sized([120.0, 48.0], egui::Button::new("Entendi")).clicked() {
                                dispensar = true;
                            }
                        });
                });
            if dispensar {
                self.mensagens.clear();
                if let Some(foto) = &ultima {
                    self.cartao_foto_dispensada = Some(foto.hash.clone());
                }
            }
        }
    }
}

/// Sonda os adaptadores gráficos ANTES da janela e devolve o primeiro que
/// cria device + pipeline do egui de verdade: Vulkan primeiro, GLES de
/// reserva (ordem e mensagem em renderizador.rs, com teste no host).
///
/// Por que não deixar o eframe escolher: com `VULKAN | GL` ele escolhe UM
/// adaptador (o Vulkan vence o GL na ordenação do wgpu) e, se o
/// `request_device` ou o pipeline falhar no driver velho, o erro sobe e
/// nada tenta o outro backend — foi o preto-e-fecha do S8/Android 9.
/// Limites pedidos são os do próprio adaptador (Vulkan) ou os downlevel
/// do WebGL2 (GLES), nunca o `Limits::default()` do egui-wgpu, que um
/// Mali antigo pode não alcançar e recusar o device inteiro por isso.
fn sondar_renderizador() -> Result<eframe::egui_wgpu::WgpuSetupExisting, String> {
    use crate::renderizador::BackendGrafico;
    use eframe::egui_wgpu::wgpu;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let adaptadores =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN | wgpu::Backends::GL));
    let backends: Vec<Option<BackendGrafico>> = adaptadores
        .iter()
        .map(|adaptador| match adaptador.get_info().backend {
            wgpu::Backend::Vulkan => Some(BackendGrafico::Vulkan),
            wgpu::Backend::Gl => Some(BackendGrafico::Gles),
            _ => None,
        })
        .collect();
    log::info!(
        "Renderizador: {} adaptador(es) enumerado(s): {}",
        adaptadores.len(),
        adaptadores
            .iter()
            .map(|a| {
                let info = a.get_info();
                format!("{} ({:?})", info.name, info.backend)
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    // Move os adaptadores pra ordem de tentativa sem clonar (Adapter não
    // é Clone): ordena pares (índice, adaptador) pela ordem pura testada.
    let ordem = crate::renderizador::ordem_de_tentativa(&backends);
    let mut por_indice: Vec<Option<wgpu::Adapter>> =
        adaptadores.into_iter().map(Some).collect();
    let mut tentativas: Vec<(BackendGrafico, String)> = Vec::new();
    for indice in ordem {
        let Some(adaptador) = por_indice[indice].take() else { continue };
        let Some(backend) = backends[indice] else { continue };
        let info = adaptador.get_info();
        let limites_do_adaptador = adaptador.limits();
        let base = if backend == BackendGrafico::Gles {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            limites_do_adaptador.clone()
        };
        let descricao = wgpu::DeviceDescriptor {
            label: Some("lightforge janela"),
            required_limits: wgpu::Limits {
                // A janela precisa caber na textura; 8192 é o teto do
                // egui, preso ao que o adaptador realmente alcança.
                max_texture_dimension_2d: limites_do_adaptador
                    .max_texture_dimension_2d
                    .min(8192),
                ..base
            },
            ..Default::default()
        };
        let (device, queue) = match pollster::block_on(adaptador.request_device(&descricao)) {
            Ok(par) => par,
            Err(erro) => {
                log::warn!(
                    "Renderizador {} ({}) recusou o device: {erro}",
                    backend.nome(),
                    info.name
                );
                tentativas.push((backend, format!("{}: {erro}", info.name)));
                continue;
            }
        };
        // Erro de wgpu fora de escopo vira log, nunca panic: o handler
        // padrão do wgpu panica e, com panic=abort, mataria o processo
        // calado no meio do uso (mesma proteção do desktop).
        device.on_uncaptured_error(std::sync::Arc::new(|erro| {
            log::error!("wgpu (janela): {erro}");
        }));
        // Pipeline do egui de verdade, dentro de escopos de erro: device
        // que abre mas não compila o pipeline (driver velho) reprova aqui
        // e o próximo backend é tentado, em vez de preto na janela.
        // Ordem igual ao desktop (window_gpu.rs): empilha OOM ->
        // Internal -> Validation e popa na ordem reversa; pop fora de
        // ordem panica no wgpu (com panic=abort, preto-e-fecha).
        let escopo_oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let escopo_internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let escopo_validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        drop(eframe::egui_wgpu::Renderer::new(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            eframe::egui_wgpu::RendererOptions::default(),
        ));
        let erro_pipeline = pollster::block_on(escopo_validation.pop())
            .or_else(|| pollster::block_on(escopo_internal.pop()))
            .or_else(|| pollster::block_on(escopo_oom.pop()));
        if let Some(erro) = erro_pipeline {
            log::warn!(
                "Renderizador {} ({}) reprovou no pipeline do egui: {erro}",
                backend.nome(),
                info.name
            );
            tentativas.push((backend, format!("{}: pipeline recusado ({erro})", info.name)));
            continue;
        }
        log::info!(
            "Renderizador escolhido: {} em {} (driver {}).",
            backend.nome(),
            info.name,
            info.driver
        );
        return Ok(eframe::egui_wgpu::WgpuSetupExisting {
            instance,
            adapter: adaptador,
            device,
            queue,
        });
    }
    Err(crate::renderizador::mensagem_sem_renderizador(&tentativas))
}

/// Diálogo Java de erro fatal (pt-BR), pra quando nem a janela abre: não
/// depende de renderizador nenhum e segura o processo até o usuário tocar
/// em Fechar (a Activity conta a trava). Falha de JNI só entra no log — o
/// relato já foi gravado por `registrar_queda` antes desta chamada.
fn mostrar_erro_fatal(app: &AndroidApp, texto: &str) {
    use jni::objects::{Global, JObject};
    use jni::{jni_sig, jni_str, JValue};

    // SAFETY: ponteiros do AndroidApp vivo durante a chamada (mesmo padrão
    // de ler_insets_e_fonte); a Activity é emprestada, sem posse.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_global = app.activity_as_ptr() as jni::sys::jobject;
    let resultado = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let chamada = (|| -> jni::errors::Result<()> {
            // SAFETY: referência global válida enquanto o AndroidApp vive.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&activity_global)? };
            let texto_j = env.new_string(texto)?;
            env.call_method(
                &activity,
                jni_str!("mostrarErroFatal"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&texto_j)],
            )?;
            Ok(())
        })();
        if chamada.is_err() {
            env.exception_clear();
        }
        chamada
    });
    if let Err(erro) = resultado {
        log::warn!("Nao consegui mostrar o dialogo de erro fatal ({erro:?}); relato ja gravado.");
    }
}

/// Safe area (barra de status + navegacao) e `fontScale` do sistema, via
/// JNI, convertidos para dp. Falha de leitura = insets zero e fonte 1.0
/// (o app abre; a shell so nao encolhe). Recorte de camera lateral e
/// mudanca de insets apos rotacao ainda nao sao relidos: a ponte e quem
/// deve empurrar `WindowInsets` novos quando a Activity avisar.
fn ler_insets_e_fonte(app: &AndroidApp) -> (SafeInsets, f32) {
    use jni::objects::{Global, JObject};
    use jni::{jni_sig, jni_str, JValue};

    // SAFETY: ponteiros do AndroidApp vivo durante a leitura (mesmo padrao
    // de memoria.rs); a Activity e emprestada, sem posse.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_global = app.activity_as_ptr() as jni::sys::jobject;
    let resultado = vm.attach_current_thread(|env| -> jni::errors::Result<(SafeInsets, f32)> {
        let leitura = (|| -> jni::errors::Result<(SafeInsets, f32)> {
            // SAFETY: referencia global valida enquanto o AndroidApp vive.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&activity_global)? };
            let resources = env
                .call_method(&activity, jni_str!("getResources"), jni_sig!("()Landroid/content/res/Resources;"), &[])?
                .l()?;
            let metrics = env
                .call_method(&resources, jni_str!("getDisplayMetrics"), jni_sig!("()Landroid/util/DisplayMetrics;"), &[])?
                .l()?;
            let density = env.get_field(&metrics, jni_str!("density"), jni_sig!("F"))?.f()?;
            let density = if density.is_finite() && density > 0.0 { density } else { 1.0 };
            let configuration = env
                .call_method(&resources, jni_str!("getConfiguration"), jni_sig!("()Landroid/content/res/Configuration;"), &[])?
                .l()?;
            let font_scale = env.get_field(&configuration, jni_str!("fontScale"), jni_sig!("F"))?.f()?;
            let mut dimen_dp = |nome: &str| -> jni::errors::Result<f32> {
                let nome_j = env.new_string(nome)?;
                let tipo_j = env.new_string("dimen")?;
                let pacote_j = env.new_string("android")?;
                let id = env
                    .call_method(
                        &resources,
                        jni_str!("getIdentifier"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I"),
                        &[JValue::Object(&nome_j), JValue::Object(&tipo_j), JValue::Object(&pacote_j)],
                    )?
                    .i()?;
                if id == 0 {
                    return Ok(0.0);
                }
                let px = env
                    .call_method(&resources, jni_str!("getDimensionPixelSize"), jni_sig!("(I)I"), &[JValue::Int(id)])?
                    .i()?;
                Ok(px as f32 / density)
            };
            let top = dimen_dp("status_bar_height")?;
            let bottom = dimen_dp("navigation_bar_height")?;
            Ok((SafeInsets { top, bottom, left: 0.0, right: 0.0 }, font_scale))
        })();
        if leitura.is_err() {
            env.exception_clear();
        }
        leitura
    });
    match resultado {
        Ok((insets, font_scale)) => {
            log::info!("Safe area: topo {}dp, baixo {}dp; fontScale {}", insets.top, insets.bottom, font_scale);
            (insets, font_scale)
        }
        Err(erro) => {
            log::warn!("Nao consegui ler safe area/fontScale ({erro:?}); abrindo sem encolher.");
            (SafeInsets::default(), 1.0)
        }
    }
}

/// Le a memoria real do aparelho (ActivityManager via JNI) e registra o
/// orcamento mobile no engine ANTES da janela e de qualquer cache: e esse
/// envelope (fraco/medio/forte) que dimensiona caches, decodes, pool de GPU
/// e texturas da grade, no lugar do teto fixo de 1,5 GiB do desktop. Se a
/// leitura falhar, registra o perfil desconhecido (envelope conservador) —
/// abrir apertado e melhor que ser morto pelo sistema. Override manual
/// (`LIGHTCRAFT_MEMORY_MB`) continua vencendo dentro do engine.
fn registrar_orcamento_do_aparelho(app: &AndroidApp) {
    let memoria = crate::memoria::ler_memoria_aparelho(app);
    let (ram, limite, low_ram) = match memoria {
        Some(m) => {
            log::info!(
                "Memoria do aparelho: RAM total {:?} bytes, memoryClass {} MB, \
                 largeMemoryClass {} MB, lowRam {}",
                m.ram_total_bytes, m.memory_class_mb, m.large_memory_class_mb, m.low_ram
            );
            (m.ram_total_bytes, m.limite_por_app_bytes, m.low_ram)
        }
        None => (None, None, false),
    };
    let orcamento = lightcraft_engine::memory::set_mobile_memory_profile(ram, limite, low_ram);
    log::info!(
        "Orcamento de memoria: classe {:?}, envelope {} MiB (caches {} MiB, \
         decodes {} MiB, pool GPU {} MiB, stage {} MiB, grade {} MiB, reserva {} MiB, \
         preview {} px, threads render/export {}/{})",
        orcamento.classe,
        orcamento.total_bytes >> 20,
        orcamento.caches_engine >> 20,
        orcamento.decodes >> 20,
        orcamento.pool_gpu >> 20,
        orcamento.stage_caches >> 20,
        orcamento.texturas_grade >> 20,
        orcamento.reserva_sistema >> 20,
        orcamento.preview_max_px,
        orcamento.classe.render_threads(),
        orcamento.classe.export_threads(),
    );
}
