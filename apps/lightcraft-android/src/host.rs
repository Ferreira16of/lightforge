//! Janela egui mínima do spike: prova que o fork eframe/winit abre no
//! Android e desenha. A shell adaptativa e o engine entram sobre isto.

use android_activity::AndroidApp;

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
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    if let Err(erro) = eframe::run_native(
        "Lightforge",
        options,
        Box::new(|_cc| Ok(Box::new(SpikeApp))),
    ) {
        // Erro acionavel em pt-BR: o que houve e o proximo passo.
        log::error!(
            "Nao consegui abrir a janela do Lightforge: {erro}. \
             Feche o app e abra de novo; se continuar, reinicie o aparelho."
        );
    }
}

struct SpikeApp;

impl eframe::App for SpikeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Lightforge");
            ui.label("Janela aberta. A biblioteca e a edição entram nesta base.");
        });
    }
}
