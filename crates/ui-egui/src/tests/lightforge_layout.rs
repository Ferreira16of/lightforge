//! Layout Lightforge no celular: biblioteca vazia + Bem-vindo nos
//! tamanhos do Galaxy A32 (411×914), de um celular menor (360×740) e em
//! paisagem (914×411). Guarda a geometria que o Anthony reprovou na v8:
//! dock de ações encaixado acima da navegação (sem flutuar nem
//! duplicar), alvos ≥48dp, nada cortado nas bordas, pt-BR total sem
//! texto de desktop. Com `LIGHTFORGE_PRINTS_DIR` apontando para uma
//! pasta, grava um PNG de cada caso para conferência visual.

use crate::headless::Headless;
use crate::state::Dialog;
use crate::{LightcraftApp, Services};
use std::time::Duration;

fn app_vazio() -> LightcraftApp {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    crate::panels::empty_library::open_on_empty_library(&mut app);
    app
}

fn cena(size: [f32; 2], bem_vindo: bool) -> Headless {
    let mut app = app_vazio();
    if bem_vindo {
        app.ui.dialog = Some(Dialog::Welcome { page: 0 });
    }
    let mut h = Headless::new(app, size, 1.0);
    // Safe area de aparelho real (status + gesto): o diálogo e a nav
    // têm que morar dentro dela, nada cortado na direita (Pixel 8, v8).
    crate::mobile_shell::set_safe_insets(
        &h.view.ctx,
        crate::mobile_shell::SafeInsets { top: 24.0, bottom: 16.0, left: 0.0, right: 0.0 },
    );
    h.step();
    h.settle(Duration::from_secs(5));
    h.step();
    h
}

fn rect(h: &Headless, id: &str) -> egui::Rect {
    h.app
        .widgets
        .iter()
        .find(|(name, _)| name == id)
        .map(|(_, rect)| *rect)
        .unwrap_or_else(|| panic!("{id} não registrado; widgets: {:?}", h.app.widgets.iter().map(|(id, _)| id).collect::<Vec<_>>()))
}

fn dentro(rect: egui::Rect, size: [f32; 2], id: &str) {
    assert!(
        rect.left() >= -0.5 && rect.top() >= -0.5 && rect.right() <= size[0] + 0.5 && rect.bottom() <= size[1] + 0.5,
        "{id} cortado fora da tela {size:?}: {rect:?}"
    );
}

fn gravar_print(h: &Headless, nome: &str) {
    let Ok(dir) = std::env::var("LIGHTFORGE_PRINTS_DIR") else { return };
    let img = h.paint();
    let rgba = lightcraft_raster::Rgba8 {
        width: img.width(),
        height: img.height(),
        data: img.pixels.iter().map(|p| p.to_array()).collect(),
    };
    let bytes = lightcraft_codecs::encode_png(
        &lightcraft_codecs::EncodeImage::rgba8(&rgba),
        &lightcraft_codecs::EncodeMeta::default(),
    )
    .expect("encode do print");
    std::fs::create_dir_all(&dir).expect("pasta de prints");
    std::fs::write(format!("{dir}/{nome}.png"), bytes).expect("gravar print");
}

#[test]
fn biblioteca_vazia_mobile_dock_encaixado_e_pt_br() {
    for (size, nome) in [([411.0, 914.0], "grade-411x914"), ([360.0, 740.0], "grade-360x740"), ([914.0, 411.0], "grade-914x411")] {
        let h = cena(size, false);
        gravar_print(&h, nome);
        let importar = rect(&h, "dock:import");
        let camera = rect(&h, "dock:camera");
        for (id, r) in [("dock:import", importar), ("dock:camera", camera)] {
            dentro(r, size, id);
            assert!(r.height() >= 48.0 && r.width() >= 48.0, "{id} abaixo do alvo de toque: {r:?}");
        }
        assert!(importar.right() < camera.left(), "dock sem sobreposição: {importar:?} {camera:?}");
        assert!(importar.width() > camera.width(), "o primário leva mais largura: {importar:?} {camera:?}");
        if size[1] > size[0] {
            // Retrato: o dock encosta na navegação inferior (respiro de
            // 10dp entre o botão e a nav), sem flutuar sobre o conteúdo.
            let nav = rect(&h, "bottomnav:library");
            assert!((nav.top() - importar.bottom() - 10.0).abs() < 1.5, "dock encaixado na nav: botão {importar:?}, nav {nav:?}");
            assert!((nav.bottom() - (size[1] - 16.0)).abs() < 1.5, "nav encostada na base da safe area: {nav:?}");
            let mascara = rect(&h, "bottomnav:masking");
            dentro(mascara, size, "bottomnav:masking");
        } else {
            // Paisagem: sem nav inferior, o dock encosta na base.
            assert!((importar.bottom() + 8.0 - (size[1] - 16.0)).abs() < 1.5, "dock na base da safe area: {importar:?}");
        }
        let textos = h.painted_text().join("\n");
        for esperado in ["Sua biblioteca está vazia", "Importar fotos", "Câmera manual", "Todas as fotos"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        for proibido in ["Ctrl+Shift", "arraste", "No photos", "Your library"] {
            assert!(!textos.contains(proibido), "{nome}: texto proibido {proibido:?} em:\n{textos}");
        }
        // Sem duplicação: um único Importar fotos tocável na tela.
        let importares = h.app.widgets.iter().filter(|(id, _)| id == "dock:import" || id == "button:emptyImportPhotos").count();
        assert_eq!(importares, 1, "{nome}: Importar duplicado");
        // UMA fileira só (S8 v10): um Câmera tocável e cada rótulo
        // pintado uma única vez — a reserva Java não desenha no egui.
        let cameras = h.app.widgets.iter().filter(|(id, _)| id == "dock:camera").count();
        assert_eq!(cameras, 1, "{nome}: Câmera duplicada");
        for rotulo in ["Importar fotos", "Câmera manual"] {
            assert_eq!(textos.lines().filter(|l| *l == rotulo).count(), 1, "{nome}: {rotulo} pintado mais de uma vez");
        }
    }
}

#[test]
fn bem_vindo_mobile_botoes_grandes_e_dentro_da_tela() {
    for (size, nome) in [([360.0, 740.0], "bemvindo-360x740"), ([411.0, 914.0], "bemvindo-411x914"), ([360.0, 560.0], "bemvindo-360x560")] {
        let h = cena(size, true);
        gravar_print(&h, nome);
        let voltar = rect(&h, "button:welcomeBack");
        let pular = rect(&h, "button:welcomeSkip");
        let proximo = rect(&h, "button:welcomeNext");
        for (id, r) in [("button:welcomeBack", voltar), ("button:welcomeSkip", pular), ("button:welcomeNext", proximo)] {
            dentro(r, size, id);
            assert!(r.height() >= 48.0, "{id} abaixo do alvo de toque: {r:?}");
        }
        assert!(voltar.right() < pular.left() && pular.right() < proximo.left(), "botões sem sobreposição");
        assert!(proximo.width() > voltar.width(), "Próximo é o primário flexível: {proximo:?}");
        let janela = rect(&h, "dialog:window");
        assert!(
            janela.left() >= 8.0 && janela.right() <= size[0] - 8.0 && janela.top() >= 24.0 && janela.bottom() <= size[1] - 16.0,
            "diálogo dentro da safe area, sem corte na direita: {janela:?} em {size:?}"
        );
        // A navegação inferior continua visível abaixo do diálogo
        // (o véu escurece, mas a barra não some nem é coberta).
        let nav = rect(&h, "bottomnav:library");
        if size[1] >= 700.0 {
            assert!(nav.top() >= janela.bottom() - 1.0, "nav visível abaixo do diálogo: nav {nav:?}, diálogo {janela:?}");
        } else {
            // Altura curta: o modal pode encostar na nav sob o véu —
            // o que nunca pode é o dock cobrir Voltar/Pular/Próximo.
            assert!(proximo.bottom() <= janela.bottom(), "rodapé do modal dentro dele: {proximo:?} em {janela:?}");
        }
        // Dock some sob o modal em qualquer altura: nenhum botão
        // Importar/Câmera registrado nem pintado por cima do rodapé.
        assert!(
            !h.app.widgets.iter().any(|(id, _)| id == "dock:import" || id == "dock:camera"),
            "{nome}: dock presente sob o Bem-vindo"
        );
        let textos = h.painted_text().join("\n");
        assert!(!textos.lines().any(|l| l == "Importar fotos"), "{nome}: botão Importar pintado sob o modal:\n{textos}");
        for esperado in ["LIGHTFORGE", "Próximo", "Pular", "Voltar"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        for proibido in ["Ctrl+Shift", "LightCraft", "Next", "Skip"] {
            assert!(!textos.contains(proibido), "{nome}: texto proibido {proibido:?} em:\n{textos}");
        }
    }
}
