//! Lightforge v19 (Anthony no A32, 2026-12-30): "Deixe o app mais
//! liso e o arrastar e expandir tá PÉSSIMO, corrija".
//!
//! Causa: a folha só tinha 3 alturas e o gesto era um passo a cada
//! 28dp de dedo — entre passos ela não se mexia e no passo pulava
//! ~200dp sem animação. Agora a altura segue o dedo 1:1 no mesmo
//! frame e encaixa animada ao soltar (posição + velocidade), o botão
//! toque na alça alterna animado (botão Expandir/Recolher saiu na
//! v20: só arrastar), e
//! ocioso ninguém pede repaint imediato.
//! Com `LIGHTFORGE_PRINTS_DIR`, grava os prints de conferência.

use std::time::Duration;

use crate::headless::Headless;
use crate::state::{RightPanel, ViewMode};
use crate::{LightcraftApp, Services};

fn cena(size: [f32; 2], tela: &str) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.ui.left_panel = true;
    let primeira = app.session.visible_shared().1[0];
    app.session.selection = lightcraft_engine::Selection::single(primeira);
    app.ui.toast = None;
    match tela {
        "presets" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::None;
            app.ui.presets = true;
            app.ui.left_panel = false;
        }
        "editor" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
        }
        outra => panic!("tela desconhecida: {outra}"),
    }
    let mut h = Headless::new(app, size, 1.0);
    crate::mobile_shell::set_safe_insets(
        &h.view.ctx,
        crate::mobile_shell::SafeInsets { top: 24.0, bottom: 16.0, left: 0.0, right: 0.0 },
    );
    h.step();
    h.settle(Duration::from_secs(10));
    h.step();
    h
}

fn rect(h: &Headless, id: &str) -> egui::Rect {
    h.app
        .widgets
        .iter()
        .rev()
        .find(|(name, _)| name == id)
        .map(|(_, rect)| *rect)
        .unwrap_or_else(|| panic!("{id} não registrado; widgets: {:?}", h.app.widgets.iter().map(|(id, _)| id).collect::<Vec<_>>()))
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

fn toque(phase: egui::TouchPhase, pos: egui::Pos2) -> egui::Event {
    egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(0), phase, pos, force: None }
}

fn botao(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

fn pressionar(h: &mut Headless, pos: egui::Pos2) {
    h.events.push(toque(egui::TouchPhase::Start, pos));
    h.events.push(egui::Event::PointerMoved(pos));
    h.events.push(botao(pos, true));
    h.step();
}

fn mover(h: &mut Headless, pos: egui::Pos2) {
    h.events.push(toque(egui::TouchPhase::Move, pos));
    h.events.push(egui::Event::PointerMoved(pos));
    h.step();
}

fn soltar(h: &mut Headless, pos: egui::Pos2) {
    h.events.push(toque(egui::TouchPhase::End, pos));
    h.events.push(botao(pos, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
}

/// Deixa o snap animado pousar (tempo simulado anda 1/60 por frame).
fn pousar(h: &mut Headless) {
    for _ in 0..40 {
        h.step();
    }
    h.settle(Duration::from_secs(5));
    h.step();
}

fn topo(h: &Headless) -> f32 {
    rect(h, "sheet:handle").top()
}

#[test]
fn folha_v19_segue_dedo_1_para_1_e_snap_lento() {
    let mut h = cena([411.0, 914.0], "presets");
    gravar_print(&h, "presets-411x914-recolhida");
    let barra = rect(&h, "sheet:handle");
    let t0 = barra.top();
    // Dedo impreciso na alça, longe do botão.
    let de = egui::pos2(barra.left() + 64.0, barra.center().y);
    pressionar(&mut h, de);
    // Diagonal: só o vertical conta, e conta 1:1 no MESMO frame —
    // sem passo de 28dp (37dp de dedo = 37dp de folha, não 0 nem 200).
    mover(&mut h, de + egui::vec2(25.0, -37.0));
    assert!((topo(&h) - (t0 - 37.0)).abs() <= 1.5, "1:1 quebrou: topo {t0} -> {} com dy -37", topo(&h));
    mover(&mut h, de + egui::vec2(-18.0, -80.0));
    assert!((topo(&h) - (t0 - 80.0)).abs() <= 1.5, "1:1 quebrou: topo {t0} -> {} com dy -80", topo(&h));
    gravar_print(&h, "presets-411x914-meio-arrasto");
    // Segura parado (velocidade morre) e solta devagar a 80dp da
    // metade: encaixa de volta na metade, ANIMADO — no primeiro frame
    // depois de soltar ela ainda está a caminho, não teleportou.
    for _ in 0..8 {
        mover(&mut h, de + egui::vec2(-18.0, -80.0));
    }
    soltar(&mut h, de + egui::vec2(-18.0, -80.0));
    h.step();
    let a_caminho = topo(&h);
    assert!(a_caminho > t0 - 80.0 && a_caminho < t0 - 5.0, "snap teleportou ou não andou: {t0} -> {a_caminho}");
    pousar(&mut h);
    assert!((topo(&h) - t0).abs() <= 1.5, "snap lento não voltou pra metade: {t0} -> {}", topo(&h));

    // Arrasta DEVAGAR (5dp/frame = 300dp/s, sem arremesso) até perto
    // da expandida e solta: encaixa na expandida pela posição.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 64.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=40 {
        mover(&mut h, de + egui::vec2(6.0, -5.0 * passo as f32));
    }
    for _ in 0..8 {
        mover(&mut h, de + egui::vec2(6.0, -200.0));
    }
    soltar(&mut h, de + egui::vec2(6.0, -200.0));
    pousar(&mut h);
    gravar_print(&h, "presets-411x914-expandida");
    assert!(topo(&h) < t0 - 150.0, "snap lento perto da expandida não expandiu: {t0} -> {}", topo(&h));
    let textos = h.painted_text().join("\n");
    assert!(!textos.contains("Expandir") && !textos.contains("Recolher"), "botão da folha voltou (v20)");
}

#[test]
fn folha_v19_arremesso_diagonal_e_lote_unico() {
    let mut h = cena([411.0, 914.0], "presets");
    let t0 = topo(&h);
    // Arremesso pra cima: 90dp rápidos (perto da metade pela posição)
    // expandem pela velocidade.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 64.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=3 {
        mover(&mut h, de + egui::vec2(14.0 * passo as f32, -30.0 * passo as f32));
    }
    soltar(&mut h, de + egui::vec2(42.0, -90.0));
    pousar(&mut h);
    let t_expandida = topo(&h);
    assert!(t_expandida < t0 - 150.0, "arremesso pra cima não expandiu: {t0} -> {t_expandida}");

    // Lote único pra baixo (press+moves+release num frame, aparelho
    // lento): 170dp diagonais recolhem pra metade.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.top() + 10.0);
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    for passo in 1..=6 {
        let pos = de + egui::vec2(-9.0 * passo as f32, 170.0 * passo as f32 / 6.0);
        h.events.push(toque(egui::TouchPhase::Move, pos));
        h.events.push(egui::Event::PointerMoved(pos));
    }
    let fim = de + egui::vec2(-54.0, 170.0);
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    pousar(&mut h);
    assert!(topo(&h) > t_expandida + 80.0, "lote único pra baixo não recolheu: {t_expandida} -> {}", topo(&h));
    assert!((topo(&h) - t0).abs() <= 1.5, "lote único tinha que pousar na metade: {t0} -> {}", topo(&h));

    // Lote único curto (20dp): não é arremesso, fica onde estava.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 64.0, barra.center().y);
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    let fim = de + egui::vec2(10.0, -20.0);
    h.events.push(toque(egui::TouchPhase::Move, fim));
    h.events.push(egui::Event::PointerMoved(fim));
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    pousar(&mut h);
    assert!((topo(&h) - t0).abs() <= 1.5, "lote curto mexeu a folha: {t0} -> {}", topo(&h));
}

#[test]
fn folha_v19_toque_na_alca_anima_e_ocioso_sem_repaint() {
    let mut h = cena([411.0, 914.0], "editor");
    let t0 = topo(&h);
    // v20: sem botão — a barra inteira é a alça (48dp, largura toda).
    assert!(h.app.widgets.iter().all(|(id, _)| id != "sheet:expand"), "sheet:expand voltou");
    let barra = rect(&h, "sheet:handle");
    assert!(barra.height() >= 48.0 && barra.width() > 380.0, "barra não é a faixa inteira: {barra:?}");
    // Toque curto na alça (canto direito, onde morava o botão) anima:
    // no frame de soltar a folha ainda não chegou (antes teleportava),
    // depois pousa expandida.
    let toque_pos = egui::pos2(barra.right() - 60.0, barra.center().y);
    pressionar(&mut h, toque_pos);
    soltar(&mut h, toque_pos);
    assert!(topo(&h) > t0 - 120.0, "toque teleportou a folha: {t0} -> {}", topo(&h));
    pousar(&mut h);
    assert!(topo(&h) < t0 - 150.0, "toque na alça não expandiu: {t0} -> {}", topo(&h));
    // Outro toque volta pra metade do editor.
    let barra = rect(&h, "sheet:handle");
    let toque_pos = egui::pos2(barra.right() - 60.0, barra.center().y);
    pressionar(&mut h, toque_pos);
    soltar(&mut h, toque_pos);
    pousar(&mut h);
    assert!((topo(&h) - t0).abs() <= 1.5, "toque na alça não voltou: {t0} -> {}", topo(&h));

    // Ocioso: nenhum frame pede repaint imediato (redraw 60x/s parado
    // era o "não tá liso" — bateria e GPU fraca sofrendo à toa).
    let mut imediatos = 0;
    let mut menor = Duration::MAX;
    for _ in 0..10 {
        h.step();
        if h.view.repaint_after.is_zero() {
            imediatos += 1;
        }
        menor = menor.min(h.view.repaint_after);
    }
    assert_eq!(imediatos, 0, "ocioso pedindo repaint imediato (menor espera {menor:?})");
}

#[test]
fn folha_v19_prints_matriz() {
    for (size, nome, tela) in [
        ([411.0, 914.0], "editor-411x914", "editor"),
        ([914.0, 411.0], "editor-914x411", "editor"),
        ([800.0, 1280.0], "editor-tablet-retrato", "editor"),
        ([1280.0, 800.0], "editor-tablet-paisagem", "editor"),
    ] {
        let h = cena(size, tela);
        gravar_print(&h, nome);
        // Onde há folha inferior, barra dentro da tela com alvo de
        // dedo e sem botão (v20); paisagem usa painel lateral.
        if let Some((_, barra)) = h.app.widgets.iter().rev().find(|(id, _)| id == "sheet:handle") {
            assert!(barra.height() >= 48.0, "{nome}: barra abaixo de 48dp: {barra:?}");
            assert!(barra.left() >= -0.5 && barra.right() <= size[0] + 0.5, "{nome}: barra cortada: {barra:?}");
            assert!(barra.bottom() <= size[1] + 0.5, "{nome}: barra fora da tela: {barra:?}");
            assert!(h.app.widgets.iter().all(|(id, _)| id != "sheet:expand"), "{nome}: sheet:expand voltou");
        }
    }
}
