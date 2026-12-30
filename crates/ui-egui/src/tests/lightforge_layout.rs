//! Layout Lightforge no celular: biblioteca vazia + Bem-vindo nos
//! tamanhos do Galaxy A32 (411×914), de um celular menor (360×740) e em
//! paisagem (914×411). Guarda a geometria que o Anthony reprovou na v8:
//! dock de ações encaixado acima da navegação (sem flutuar nem
//! duplicar), alvos ≥48dp, nada cortado nas bordas, pt-BR total sem
//! texto de desktop. Com `LIGHTFORGE_PRINTS_DIR` apontando para uma
//! pasta, grava um PNG de cada caso para conferência visual.

use crate::headless::Headless;
use crate::state::{Dialog, RightPanel, ViewMode};
use crate::{LightcraftApp, Services};
use serde_json::json;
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
        for esperado in ["Sua biblioteca está vazia", "Importar fotos", "Câmera manual", "Biblioteca", "Estilos", "Editar", "Recortar", "Máscara", "Mais"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        // Sem duplicação de título nem rótulo truncado da nav antiga.
        for proibido in ["Ctrl+Shift", "arraste", "No photos", "Your library", "Todas as fotos", "Predefiniç"] {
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

/// Cena com fotos (biblioteca demo do próprio app) numa tela dada:
/// grade, editor, predefinições, recortar, máscaras ou exportar.
fn cena_fotos(size: [f32; 2], tela: &str) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.ui.left_panel = true;
    match tela {
        "grade" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
        }
        "editor" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
        }
        "presets" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
            app.ui.presets = true;
        }
        "recortar" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Crop;
        }
        "mascaras" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Masking;
        }
        "mais" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
        }
        "exportar" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
            let _ = app.run("dialog.export", json!({}));
        }
        outra => panic!("tela desconhecida: {outra}"),
    }
    let mut h = Headless::new(app, size, 1.0);
    crate::mobile_shell::set_safe_insets(
        &h.view.ctx,
        crate::mobile_shell::SafeInsets { top: 24.0, bottom: 16.0, left: 0.0, right: 0.0 },
    );
    if tela == "mais" {
        crate::panels::strip::set_more_open(&h.view.ctx, true);
    }
    if tela == "presets" {
        // Mesmo caminho do toque em Estilos na navegação: a folha
        // aponta para Predefinições (sem isso Ferramentas vence e o
        // print de presets sai idêntico ao do editor — v12).
        crate::docking::set_mobile_panel(&h.view.ctx, Some(crate::docking::Panel::Presets));
    }
    h.step();
    h.settle(Duration::from_secs(30));
    h.step();
    h
}

/// Prints de todas as telas principais nos três tamanhos de prova.
/// Rodar com `LIGHTFORGE_PRINTS_DIR=<pasta> cargo test -p
/// lightcraft-ui-egui --lib prints_todas -- --ignored --nocapture`.
/// Não roda na suíte normal: renderizar a demo em 12 cenas é lento e
/// o que ele guarda é a conferência visual, feita abrindo os PNGs.
#[test]
#[ignore = "prints visuais: rodar com LIGHTFORGE_PRINTS_DIR"]
fn prints_todas_as_telas() {
    for (size, sufixo) in [([411.0, 914.0], "411x914"), ([360.0, 740.0], "360x740"), ([914.0, 411.0], "914x411")] {
        for tela in ["grade", "editor", "presets", "recortar", "mascaras", "mais", "exportar"] {
            let h = cena_fotos(size, tela);
            gravar_print(&h, &format!("{tela}-{sufixo}"));
            println!("{tela}-{sufixo} textos: {:?}", h.painted_text());
        }
    }
}

/// Navegação v12 com foto: editor sem dock Importar/Câmera (ele mora
/// na biblioteca), voltar da barra da foto presente, folha Mais com
/// linhas grandes, rail rotulado na paisagem e cadeia do voltar
/// previsível (ferramenta → Editar → grade).
#[test]
fn navegacao_v12_editor_mais_e_voltar() {
    let h = cena_fotos([411.0, 914.0], "editor");
    assert!(
        !h.app.widgets.iter().any(|(id, _)| id == "dock:import" || id == "dock:camera"),
        "dock de importar não mora no editor"
    );
    // Escolher fotos (culling por avaliação) saiu do app inteiro na
    // v16 por ordem do Anthony: nem no editor, nem na grade.
    assert!(
        !h.app.widgets.iter().any(|(id, _)| id == "button:choosePhotos"),
        "Escolher fotos não mora no editor"
    );
    let h = cena_fotos([411.0, 914.0], "grade");
    assert!(
        !h.app.widgets.iter().any(|(id, _)| id == "button:choosePhotos"),
        "Escolher fotos não mora na grade"
    );
    let h = cena_fotos([411.0, 914.0], "presets");
    let textos = h.painted_text().join("\n");
    assert!(textos.contains("Predefinições"), "presets abre Predefinições, não o editor:\n{textos}");
    dentro(rect(&h, "topbar:back"), [411.0, 914.0], "topbar:back");
    dentro(rect(&h, "topbar:export"), [411.0, 914.0], "topbar:export");
    for id in ["library", "presets", "edit", "crop", "masking", "more"] {
        dentro(rect(&h, &format!("bottomnav:{id}")), [411.0, 914.0], id);
    }
    let textos = h.painted_text().join("\n");
    for esperado in ["Biblioteca", "Estilos", "Editar", "Recortar", "Máscara", "Mais", "Exportar"] {
        assert!(textos.contains(esperado), "editor: falta {esperado:?} em:\n{textos}");
    }

    let h = cena_fotos([411.0, 914.0], "mais");
    for id in ["more:remove", "more:redeye", "more:versions", "more:activity", "more:keywords", "more:info", "more:export", "more:settings"] {
        let r = rect(&h, id);
        dentro(r, [411.0, 914.0], id);
        assert!(r.height() >= 48.0, "{id} abaixo do alvo de toque: {r:?}");
    }
    let textos = h.painted_text().join("\n");
    for esperado in ["Mais ferramentas", "Remover", "Olhos vermelhos", "Versões", "Histórico", "Palavras-chave", "Informações", "Exportar foto", "Configurações"] {
        assert!(textos.contains(esperado), "mais: falta {esperado:?} em:\n{textos}");
    }

    // Paisagem: rail rotulado à direita, sem barra inferior.
    let h = cena_fotos([914.0, 411.0], "editor");
    for id in ["library", "presets", "edit", "crop", "masking", "more"] {
        dentro(rect(&h, &format!("railnav:{id}")), [914.0, 411.0], id);
    }
    assert!(!h.app.widgets.iter().any(|(id, _)| id.starts_with("bottomnav:")), "paisagem sem barra inferior");

    // Voltar: Máscara → Editar (continua na foto) → grade.
    let mut h = cena_fotos([411.0, 914.0], "mascaras");
    h.app.run("view.back", json!({})).expect("voltar da máscara");
    assert_eq!(h.app.ui.view, ViewMode::Detail, "voltar da ferramenta fica na foto");
    assert_ne!(h.app.ui.right, RightPanel::Masking, "voltar sai da máscara");
    h.app.run("view.back", json!({})).expect("voltar do editor");
    assert!(h.app.ui.view.is_grid(), "segundo voltar vai à grade: {:?}", h.app.ui.view);
}

/// v13 (lab S8 v12): aviso "Entendi" uma vez só — dispensado, o mesmo
/// texto não volta a cobrir o editor.
#[test]
fn aviso_entendi_uma_vez_so() {
    let mut h = cena_fotos([411.0, 914.0], "editor");
    h.app.ui.toast = Some(("Foto importada".to_string(), f64::MAX, None));
    h.step();
    let textos = h.painted_text().join("\n");
    assert!(textos.contains("Foto importada"), "aviso aparece:\n{textos}");
    gravar_print(&h, "editor-aviso-411x914");
    let toast = rect(&h, "toast");
    let centro = toast.center();
    h.events.push(egui::Event::PointerMoved(centro));
    h.events.push(egui::Event::PointerButton {
        pos: centro,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    h.events.push(egui::Event::PointerButton {
        pos: centro,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    assert!(h.app.ui.toast.is_none(), "toque dispensa o aviso");
    // Mesmo texto de novo: não reaparece sobre o conteúdo.
    h.app.ui.toast = Some(("Foto importada".to_string(), f64::MAX, None));
    h.step();
    let textos = h.painted_text().join("\n");
    assert!(!textos.contains("Foto importada"), "aviso dispensado não volta:\n{textos}");
    gravar_print(&h, "editor-sem-aviso-411x914");
}

/// v14: editor do celular simplificado — foto grande, chips de grupo,
/// UMA ferramenta por vez (Luz primeiro, Exposição visível sem rolar),
/// sem histograma/perfil/cabeçalho roubando a tela. Ajustes guarda o
/// resto. Anthony reprovou a v13: "muita coisa numa tela só, foto
/// pequena".
#[test]
fn editor_mobile_um_grupo_por_vez_foto_grande() {
    for (size, nome) in [([411.0, 914.0], "editor-v14-411x914"), ([360.0, 740.0], "editor-v14-360x740")] {
        let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
        app.ui.language = crate::i18n::Locale::PtBr;
        app.ui.settings.gpu = false;
        app.ui.view = ViewMode::Detail;
        app.ui.right = RightPanel::Edit;
        let mut h = Headless::new(app, size, 1.0);
        crate::mobile_shell::set_safe_insets(
            &h.view.ctx,
            crate::mobile_shell::SafeInsets { top: 24.0, bottom: 16.0, left: 0.0, right: 0.0 },
        );
        h.step();
        h.settle(Duration::from_secs(5));
        h.step();
        gravar_print(&h, nome);
        // Chips visíveis, alvo de dedo, dentro da tela.
        for chip in ["chip:light", "chip:color", "chip:effects"] {
            let r = rect(&h, chip);
            dentro(r, size, chip);
            assert!(r.height() >= 48.0, "{chip} abaixo do alvo de toque: {r:?}");
        }
        // Foto com a maior parte da tela.
        let canvas = h.app.canvas_rect.expect("canvas do editor");
        assert!(canvas.height() > size[1] * 0.44, "{nome}: foto pequena demais, canvas {canvas:?} em {size:?}");
        // Exposição visível sem rolar, acima da navegação.
        let track = rect(&h, "slider:light.exposure");
        dentro(track, size, "slider:light.exposure");
        assert!(track.height() >= 48.0, "alvo do slider menor que 48dp: {track:?}");
        let nav = rect(&h, "bottomnav:library");
        assert!(track.bottom() < nav.top(), "{nome}: slider atrás da navegação: {track:?} nav {nav:?}");
        let textos = h.painted_text().join("\n");
        for esperado in ["Luz", "Cor", "Efeitos", "Exposição", "Contraste"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        for proibido in ["Histograma", "Perfil", "Auto Fix", "Temperatura", "Intensidade", "Saturação"] {
            assert!(!textos.contains(proibido), "{nome}: {proibido:?} roubando a tela do grupo Luz em:\n{textos}");
        }
        // Tocar no chip Cor troca o grupo inteiro.
        let cor = rect(&h, "chip:color");
        let centro = cor.center();
        h.events.push(egui::Event::PointerMoved(centro));
        h.events.push(egui::Event::PointerButton { pos: centro, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
        h.step();
        h.events.push(egui::Event::PointerButton { pos: centro, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.events.push(egui::Event::PointerGone);
        h.step();
        h.settle(Duration::from_secs(5));
        h.step();
        let textos = h.painted_text().join("\n");
        assert!(textos.contains("Balanço de branco"), "{nome}: grupo Cor sem Balanço de branco em:\n{textos}");
        assert!(!textos.contains("Exposição"), "{nome}: Exposição vazou pro grupo Cor em:\n{textos}");
        // Ajustes guarda histograma, perfil e Auto Fix.
        crate::mobile_shell::set_grupo_editor(&h.view.ctx, "ajustes");
        h.step();
        h.settle(Duration::from_secs(5));
        h.step();
        if size[0] > 400.0 {
            gravar_print(&h, "editor-v14-ajustes-411x914");
        }
        let textos = h.painted_text().join("\n");
        for esperado in ["Auto Fix", "ISO 100"] {
            assert!(textos.contains(esperado), "{nome}: Ajustes sem {esperado:?} em:\n{textos}");
        }
    }
}
