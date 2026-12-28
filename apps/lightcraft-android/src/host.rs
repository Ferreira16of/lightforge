//! Host Android do Lightforge: abre a UI ORIGINAL do LightCraft
//! (`LightcraftApp` + engine) com o arranjo responsivo do
//! `mobile_layout`/`mobile_shell` (folha inferior no retrato, painel
//! lateral na paisagem, barra inferior rotulada, toque ≥48dp, pt-BR).
//! Nada de tela demo: painéis, ordem, controles e nomes são os do
//! original. O host injeta safe area (WindowInsets) e `fontScale`, liga a
//! ponte da biblioteca copy-in e mostra as mensagens dela sobre o app:
//! nenhuma falha de import/export/share some.

use android_activity::AndroidApp;
use lightcraft_ui_egui::mobile_shell::SafeInsets;

/// Ponto de entrada chamado pelo NativeActivity.
///
/// # Safety
/// Chamado uma única vez pelo runtime Android com um `AndroidApp` válido;
/// o nome precisa ser exatamente `android_main` para o android-activity.
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: AndroidApp) {
    // pt-BR por padrao na primeira abertura, independente do idioma do
    // sistema; a escolha do usuario nas configuracoes persiste e vence.
    lightcraft_ui_egui::i18n::set_default_language(lightcraft_ui_egui::i18n::Locale::PtBr);
    registrar_orcamento_do_aparelho(&app);
    // Safe area + escala de fonte do sistema, lidas antes da janela e
    // injetadas na shell no primeiro frame.
    let (insets, font_scale) = ler_insets_e_fonte(&app);
    // Biblioteca copy-in: liga a ponte com a LightforgeActivity (picker,
    // share intent, MediaStore) antes da janela; intents que chegaram com
    // o app fechado ja estao na fila da ponte.
    let dir_biblioteca = crate::ponte_android::inicializar(&app);
    // Botao Importar original da UI abre o photo picker do Android (sem
    // permissao ampla); a foto volta pela ponte e entra no catalogo.
    lightcraft_ui_egui::mobile_shell::set_gallery_import_hook(
        crate::ponte_android::abrir_seletor,
    );
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    if let Err(erro) = eframe::run_native(
        "Lightforge",
        options,
        Box::new(move |cc| {
            lightcraft_ui_egui::theme::install_fonts(&cc.egui_ctx);
            Ok(Box::new(LightforgeApp::new(insets, font_scale, dir_biblioteca)))
        }),
    ) {
        // Erro acionavel em pt-BR: o que houve e o proximo passo.
        log::error!(
            "Nao consegui abrir a janela do Lightforge: {erro}. \
             Feche o app e abra de novo; se continuar, reinicie o aparelho."
        );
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
}

impl LightforgeApp {
    fn new(
        insets: SafeInsets,
        font_scale: f32,
        dir_biblioteca: Option<std::path::PathBuf>,
    ) -> Self {
        let mut session = lightcraft_engine::Session::new()
            .with_fs()
            .with_system_clock();
        let mut mensagens = Vec::new();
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.aplicado {
            self.aplicado = true;
            lightcraft_ui_egui::mobile_shell::set_safe_insets(ui.ctx(), self.insets);
            lightcraft_ui_egui::mobile_shell::set_font_scale(ui.ctx(), self.font_scale);
            // fontScale do sistema vira o zoom da UI (limitado na shell).
            ui.ctx().set_zoom_factor(lightcraft_ui_egui::mobile_shell::font_scale(ui.ctx()));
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
                    self.mensagens.push(texto);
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
        // Import/export rodam em thread separada e avisam pela fila.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        // A UI original na janela toda; o arranjo responsivo (folha, barra
        // inferior, painel lateral) sai do mobile_layout dentro dela.
        self.app.ui(ui);
        // Botao da camera manual (56dp), canto inferior direito acima da
        // barra: abre a CameraManualActivity (Camera2/DNG, fallback JPEG
        // honesto). A UI original continua inteira atras.
        {
            let insets = lightcraft_ui_egui::mobile_shell::safe_insets(ui.ctx());
            egui::Area::new(egui::Id::unique("lightforge-camera-botao"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0 - insets.right, -76.0 - insets.bottom))
                .show(ui.ctx(), |ui| {
                    if ui.add_sized([132.0, 56.0], egui::Button::new("Câmera manual")).clicked() {
                        crate::ponte_android::abrir_camera();
                    }
                });
        }
        // Cartao da biblioteca sobre o app: ultima foto importada com
        // salvar/compartilhar (48dp) e as mensagens recentes, com botao
        // Entendi para dispensar. Some quando nao ha nada a mostrar.
        let ultima = crate::ponte_android::ultima_foto();
        if ultima.is_some() || !self.mensagens.is_empty() {
            let insets = lightcraft_ui_egui::mobile_shell::safe_insets(ui.ctx());
            egui::Area::new(egui::Id::new("lightforge-biblioteca-cartao"))
                .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0 + insets.left, -76.0 - insets.bottom))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(0x17, 0x17, 0x1D))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2A, 0x2A, 0x32)))
                        .corner_radius(16.0)
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.set_max_width(340.0);
                            if let Some(foto) = &ultima {
                                ui.label(format!("Ultima foto: {}", foto.nome_original));
                                ui.horizontal(|ui| {
                                    if ui.add_sized([150.0, 48.0], egui::Button::new("Salvar na galeria")).clicked() {
                                        crate::ponte_android::exportar_ultima_para_galeria();
                                    }
                                    if ui.add_sized([130.0, 48.0], egui::Button::new("Compartilhar")).clicked() {
                                        crate::ponte_android::compartilhar_ultima();
                                    }
                                });
                            }
                            for mensagem in self.mensagens.iter().rev().take(10) {
                                ui.label(mensagem);
                            }
                            if !self.mensagens.is_empty()
                                && ui.add_sized([120.0, 48.0], egui::Button::new("Entendi")).clicked()
                            {
                                self.mensagens.clear();
                            }
                        });
                });
        }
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
