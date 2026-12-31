//! Lightforge v20 (Anthony no A32, 2026-12-30 21:03): "O arrastar
//! ainda ta horrivel, mt travado, e tira esse botao de expandir e
//! tals, só o arrastar e pronto".
//!
//! Sem botão Expandir/Recolher: a barra inteira é a alça. E durante o
//! arrasto o conteúdo da folha NÃO é redesenhado (congelado atrás
//! de um fundo simples): antes cada frame do gesto relayoutava o
//! painel inteiro (linhas de preset/slider/grade + textos) disputando
//! a CPU fraca com o próprio dedo — frame longo, moves coalescidos,
//! folha andando em pulos. O conteúdo volta no frame em que a folha
//! pousa. Com `LIGHTFORGE_PRINTS_DIR`, grava os prints de conferência.

use std::time::{Duration, Instant};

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
        "grade" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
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

fn tem(h: &Headless, id: &str) -> bool {
    h.app.widgets.iter().any(|(name, _)| name == id)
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

fn sem_botao(h: &Headless, onde: &str) {
    assert!(!tem(h, "sheet:expand"), "{onde}: botão Expandir ainda registrado");
    let textos = h.painted_text().join("\n");
    for proibido in ["Expandir", "Recolher"] {
        assert!(!textos.contains(proibido), "{onde}: texto {proibido:?} ainda na tela:\n{textos}");
    }
}

#[test]
fn folha_v20_sem_botao_so_arrastar() {
    let mut h = cena([411.0, 914.0], "presets");
    gravar_print(&h, "presets-411x914-recolhida");
    sem_botao(&h, "presets recolhida");
    let barra = rect(&h, "sheet:handle");
    assert!(barra.height() >= 48.0 && barra.width() > 380.0, "barra é a faixa inteira: {barra:?}");
    let t0 = barra.top();

    // Arrastar pelo canto DIREITO da barra (onde morava o botão):
    // agora é alça como o resto, sobe 1:1.
    let de = egui::pos2(barra.right() - 40.0, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(-22.0, -90.0));
    assert!((topo(&h) - (t0 - 90.0)).abs() <= 1.5, "arrasto no canto direito não seguiu 1:1: {t0} -> {}", topo(&h));
    gravar_print(&h, "presets-411x914-meio-arrasto");
    sem_botao(&h, "presets meio-arrasto");
    // Solta devagar perto da expandida (arrasta mais, segura, solta).
    for passo in 1..=20 {
        mover(&mut h, de + egui::vec2(-22.0, -90.0 - 6.0 * passo as f32));
    }
    for _ in 0..8 {
        mover(&mut h, de + egui::vec2(-22.0, -210.0));
    }
    soltar(&mut h, de + egui::vec2(-22.0, -210.0));
    pousar(&mut h);
    gravar_print(&h, "presets-411x914-expandida");
    // v21: fica exatamente nos 210dp onde soltou, sem trava.
    assert!((topo(&h) - (t0 - 210.0)).abs() <= 1.5, "não ficou onde soltou: {t0} -> {}", topo(&h));
    sem_botao(&h, "presets expandida");

    // Toque curto na alça não alterna mais (v21): só arrastar.
    let barra = rect(&h, "sheet:handle");
    let toque_pos = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, toque_pos);
    soltar(&mut h, toque_pos);
    pousar(&mut h);
    assert!((topo(&h) - (t0 - 210.0)).abs() <= 1.5, "toque na alça mexeu a folha: {t0} -> {}", topo(&h));
    sem_botao(&h, "presets depois do toque");
}

#[test]
fn folha_v20_arrasto_impreciso_lento_rapido_e_lote() {
    let mut h = cena([411.0, 914.0], "editor");
    let t0 = topo(&h);
    sem_botao(&h, "editor");

    // Lento e diagonal (2dp/frame, deriva lateral maior que o
    // vertical no começo): segue 1:1 e, soltando devagar a 60dp,
    // FICA nos 60dp (v21, sem snap de volta).
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 50.0, barra.top() + 12.0);
    pressionar(&mut h, de);
    for passo in 1..=30 {
        mover(&mut h, de + egui::vec2(3.0 * passo as f32, -2.0 * passo as f32));
    }
    assert!((topo(&h) - (t0 - 60.0)).abs() <= 1.5, "arrasto lento diagonal não seguiu 1:1: {t0} -> {}", topo(&h));
    for _ in 0..8 {
        mover(&mut h, de + egui::vec2(90.0, -60.0));
    }
    soltar(&mut h, de + egui::vec2(90.0, -60.0));
    pousar(&mut h);
    assert!((topo(&h) - (t0 - 60.0)).abs() <= 1.5, "soltar devagar não ficou onde soltou: {t0} -> {}", topo(&h));

    // Rápido (arremesso): 90dp em 3 frames param nos 90dp (v21).
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x + 80.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=3 {
        mover(&mut h, de + egui::vec2(-16.0 * passo as f32, -30.0 * passo as f32));
    }
    soltar(&mut h, de + egui::vec2(-48.0, -90.0));
    pousar(&mut h);
    let t_expandida = topo(&h);
    assert!((t_expandida - (t0 - 150.0)).abs() <= 1.5, "arremesso não parou onde soltou: {t0} -> {t_expandida}");

    // Lote único (press+moves+release num frame só, aparelho lento)
    // pra baixo 170dp: para 20dp abaixo da metade inicial.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.right() - 60.0, barra.top() + 10.0);
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    for passo in 1..=6 {
        let pos = de + egui::vec2(8.0 * passo as f32, 170.0 * passo as f32 / 6.0);
        h.events.push(toque(egui::TouchPhase::Move, pos));
        h.events.push(egui::Event::PointerMoved(pos));
    }
    let fim = de + egui::vec2(48.0, 170.0);
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    pousar(&mut h);
    assert!((topo(&h) - (t0 + 20.0)).abs() <= 1.5, "lote único não parou onde soltou: {t0} -> {}", topo(&h));
    sem_botao(&h, "editor fim");
}

/// Medição do frame do arrasto (evidência, não chute): mediana do
/// tempo de `step()` e contagem de shapes/textos do frame parado vs
/// frame arrastando, nas três folhas. No A32 o frame parado já é o
/// teto; o do arrasto tem que ser MENOR (conteúdo congelado), senão
/// cada move espera o painel inteiro relayoutar e a folha pula.
#[test]
fn folha_v20_medir_frame_arrasto() {
    fn mediana(mut valores: Vec<f64>) -> f64 {
        valores.sort_by(f64::total_cmp);
        valores[valores.len() / 2]
    }
    for tela in ["presets", "editor", "grade"] {
        let mut h = cena([411.0, 914.0], tela);
        // Frame parado (redesenho completo, sem gesto).
        let mut tempos_parado = Vec::new();
        for _ in 0..15 {
            let inicio = Instant::now();
            h.step();
            tempos_parado.push(inicio.elapsed().as_secs_f64() * 1000.0);
        }
        let shapes_parado = h.view.painted_shapes().len();
        let textos_parado = h.painted_text().len();
        // Arrastando: press na alça + moves de 6dp (sobe e desce pra
        // não bater nas âncoras).
        let barra = rect(&h, "sheet:handle");
        let de = egui::pos2(barra.center().x, barra.center().y);
        pressionar(&mut h, de);
        let mut tempos_arrasto = Vec::new();
        let mut regioes = (0, 0, 0, 0);
        let mut shapes_arrasto = 0;
        let mut textos_arrasto = 0;
        for passo in 0..30 {
            let dy = if passo < 15 { -6.0 * (passo + 1) as f32 } else { -90.0 + 6.0 * (passo - 14) as f32 };
            let pos = de + egui::vec2(4.0, dy);
            h.events.push(toque(egui::TouchPhase::Move, pos));
            h.events.push(egui::Event::PointerMoved(pos));
            let inicio = Instant::now();
            h.step();
            tempos_arrasto.push(inicio.elapsed().as_secs_f64() * 1000.0);
            shapes_arrasto = shapes_arrasto.max(h.view.painted_shapes().len());
            textos_arrasto = textos_arrasto.max(h.painted_text().len());
            regioes = {
                let barra = rect(&h, "sheet:handle");
                let (mut t, mut c, mut f, mut n) = (0, 0, 0, 0);
                for clipped in &h.view.shapes {
                    let y = clipped.shape.visual_bounding_rect().center().y;
                    if y < 130.0 {
                        t += 1;
                    } else if y > 914.0 - 100.0 {
                        n += 1;
                    } else if y >= barra.top() - 60.0 {
                        f += 1;
                    } else {
                        c += 1;
                    }
                }
                (t, c, f, n)
            };
        }
        soltar(&mut h, de);
        pousar(&mut h);
        println!("MEDIDA v20 {tela} regiões arrasto: topo={} canvas={} folha={} nav={}", regioes.0, regioes.1, regioes.2, regioes.3);
        println!(
            "MEDIDA v20 {tela}: parado {:.2}ms shapes={} textos={} | arrasto {:.2}ms shapes={} textos={}",
            mediana(tempos_parado),
            shapes_parado,
            textos_parado,
            mediana(tempos_arrasto),
            shapes_arrasto,
            textos_arrasto
        );
        // O frame do arrasto desenha bem menos que o parado: o
        // conteúdo da folha está congelado, só barra+foto+nav andam.
        assert!(
            shapes_arrasto * 4 < shapes_parado * 3,
            "{tela}: frame do arrasto quase tão pesado quanto o parado ({shapes_arrasto} vs {shapes_parado} shapes) — conteúdo não congelou"
        );
        assert!(
            textos_arrasto < textos_parado,
            "{tela}: textos do arrasto ({textos_arrasto}) não caíram vs parado ({textos_parado})"
        );
    }
}

#[test]
fn folha_v20_prints_matriz() {
    for (size, nome, tela) in [
        ([411.0, 914.0], "editor-411x914", "editor"),
        ([914.0, 411.0], "editor-914x411", "editor"),
        ([800.0, 1280.0], "editor-tablet-retrato", "editor"),
        ([1280.0, 800.0], "editor-tablet-paisagem", "editor"),
        ([411.0, 914.0], "grade-411x914", "grade"),
    ] {
        let h = cena(size, tela);
        gravar_print(&h, nome);
        if let Some((_, barra)) = h.app.widgets.iter().rev().find(|(id, _)| id == "sheet:handle") {
            assert!(barra.height() >= 48.0, "{nome}: barra abaixo de 48dp: {barra:?}");
            assert!(barra.left() >= -0.5 && barra.right() <= size[0] + 0.5, "{nome}: barra cortada: {barra:?}");
            assert!(barra.bottom() <= size[1] + 0.5, "{nome}: barra fora da tela: {barra:?}");
            sem_botao(&h, nome);
        }
    }
}
