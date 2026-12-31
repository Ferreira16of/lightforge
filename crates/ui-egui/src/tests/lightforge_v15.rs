//! Lightforge v15 (reprovação do Anthony no A32, 2026-12-30):
//! "biblioteca tem botoes confusos; recortar tá mt ruim; melhore
//! exibição das partes; aquele negócio pra arrastar pra cima nem
//! funciona; aquele de avaliar a imagem e tals".
//!
//! Cada teste aqui arrasta/toca com dedo impreciso (diagonal, fora do
//! centro) e confere o ESTADO mudar — não só o desenho existir:
//! folha sobe no arrasto (sem botão desde a v20), alça do recorte move o
//! retângulo, estrela/flag mudam a foto, Cancelar desfaz o recorte.
//! Com `LIGHTFORGE_PRINTS_DIR`, grava os prints de conferência visual.

use std::time::Duration;

use serde_json::json;

use crate::headless::Headless;
use crate::state::{RightPanel, ViewMode};
use crate::{LightcraftApp, Services};

fn cena(size: [f32; 2], tela: &str) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.ui.left_panel = true;
    // Foto ativa conhecida, sem avaliação/marca: o teste mede a mudança.
    let primeira = app.session.visible_shared().1[0];
    app.session.selection = lightcraft_engine::Selection::single(primeira);
    let _ = app.run("photo.rate", json!({"rating": 0}));
    let _ = app.run("photo.flag", json!({"flag": "none"}));
    app.ui.toast = None;
    match tela {
        "grade" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
        }
        "editor" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Edit;
        }
        "recortar" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::Crop;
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

/// Toque de dedo num ponto (press e release em frames separados).
fn tocar(h: &mut Headless, pos: egui::Pos2) {
    h.events.push(toque(egui::TouchPhase::Start, pos));
    h.events.push(egui::Event::PointerMoved(pos));
    h.events.push(botao(pos, true));
    h.step();
    h.events.push(toque(egui::TouchPhase::End, pos));
    h.events.push(botao(pos, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    h.settle(Duration::from_secs(5));
    h.step();
}

/// Arrasto de dedo impreciso: press fora do centro ideal, moves em
/// diagonal (deriva no eixo que não interessa), release longe.
fn arrastar(h: &mut Headless, de: egui::Pos2, delta: egui::Vec2) {
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    h.step();
    for passo in 1..=8 {
        let pos = de + delta * (passo as f32 / 8.0);
        h.events.push(toque(egui::TouchPhase::Move, pos));
        h.events.push(egui::Event::PointerMoved(pos));
        h.step();
    }
    let fim = de + delta;
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    h.settle(Duration::from_secs(5));
    h.step();
}

#[test]
fn biblioteca_v15_poucos_botoes_com_nome_e_grade_grande() {
    for (size, nome) in [([411.0, 914.0], "biblioteca-411x914"), ([360.0, 740.0], "biblioteca-360x740")] {
        let h = cena(size, "grade");
        gravar_print(&h, nome);
        // Botões nomeados, alvo de dedo.
        for id in ["dock:import", "dock:camera", "sheet:handle"] {
            let r = rect(&h, id);
            assert!(r.height() >= 48.0, "{nome}: {id} abaixo de 48dp: {r:?}");
            assert!(r.left() >= -0.5 && r.right() <= size[0] + 0.5, "{nome}: {id} cortado: {r:?}");
        }
        // Os confusos saíram da grade: sem estrela/flag miúda, sem
        // slider de miniatura, sem compartilhar mudo.
        for id in ["star:bottom:1", "flag:pick", "flag:reject", "slider:thumbSize", "icon:share"] {
            assert!(!tem(&h, id), "{nome}: {id} ainda na biblioteca");
        }
        let textos = h.painted_text().join("\n");
        for esperado in ["Menu", "Filtros", "Importar fotos", "Biblioteca", "Arraste"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        assert!(!textos.lines().any(|l| l.trim() == "…" || l.trim() == "..."), "{nome}: menu mudo … em:\n{textos}");
        // Grade domina: canvas com a maior parte da altura útil.
        let canvas = h.app.canvas_rect.expect("canvas da grade");
        assert!(canvas.height() > size[1] * 0.45, "{nome}: grade pequena, canvas {canvas:?}");
    }
}

#[test]
fn folha_v15_arrastar_pra_cima_funciona_sem_botao() {
    let mut h = cena([411.0, 914.0], "editor");
    gravar_print(&h, "editor-411x914");
    let barra = rect(&h, "sheet:handle");
    assert!(barra.height() >= 48.0 && barra.width() > 300.0, "barra da folha é a faixa inteira: {barra:?}");
    let topo_antes = barra.top();

    // Arrastar pra cima com dedo impreciso (deriva lateral): a folha sobe.
    arrastar(&mut h, egui::pos2(barra.left() + 70.0, barra.center().y), egui::vec2(36.0, -150.0));
    let barra_expandida = rect(&h, "sheet:handle");
    gravar_print(&h, "folha-expandida-411x914");
    assert!(
        barra_expandida.top() < topo_antes - 80.0,
        "arrastar pra cima não expandiu a folha: topo {topo_antes} -> {}",
        barra_expandida.top()
    );
    // v20: sem botão Expandir/Recolher — só arrastar.
    let textos = h.painted_text().join("\n");
    assert!(!textos.contains("Expandir") && !textos.contains("Recolher"), "botão da folha voltou:\n{textos}");
    assert!(!tem(&h, "sheet:expand"), "sheet:expand voltou");

    // Arrastar pra baixo recolhe de volta.
    arrastar(&mut h, egui::pos2(barra_expandida.left() + 70.0, barra_expandida.center().y), egui::vec2(-28.0, 170.0));
    let barra_recolhida = rect(&h, "sheet:handle");
    gravar_print(&h, "folha-recolhida-411x914");
    assert!(
        barra_recolhida.top() > barra_expandida.top() + 80.0,
        "arrastar pra baixo não recolheu: {} -> {}",
        barra_expandida.top(),
        barra_recolhida.top()
    );

    // Espera a guarda anti-clique-sintético do arrasto anterior passar.
    for _ in 0..30 {
        h.step();
    }
    // Toque curto na alça alterna sem arrastar (v20: sem botão,
    // a barra inteira é a alça).
    let barra_toque = rect(&h, "sheet:handle");
    tocar(&mut h, egui::pos2(barra_toque.right() - 60.0, barra_toque.center().y));
    let barra_botao = rect(&h, "sheet:handle");
    assert!(
        barra_botao.top() < barra_recolhida.top() - 80.0,
        "toque na alça não expandiu: {} -> {}",
        barra_recolhida.top(),
        barra_botao.top()
    );
    // E outro toque volta.
    let barra_toque = rect(&h, "sheet:handle");
    tocar(&mut h, egui::pos2(barra_toque.right() - 60.0, barra_toque.center().y));
    let barra_final = rect(&h, "sheet:handle");
    assert!(barra_final.top() > barra_botao.top() + 40.0, "toque na alça não recolheu");
}

#[test]
fn avaliar_v15_saiu_do_app_na_v16() {
    // v16 (Anthony: "tira qlqr coisa de avaliar"): a fileira grande
    // de estrelas/marcas da v15 não existe mais no editor.
    for (size, nome) in [([411.0, 914.0], "editor-sem-avaliar-411x914"), ([360.0, 740.0], "editor-sem-avaliar-360x740")] {
        let h = cena(size, "editor");
        gravar_print(&h, nome);
        for id in ["star:bottom:1", "star:bottom:5", "flag:pick", "flag:reject", "flag:unflag"] {
            assert!(!tem(&h, id), "{nome}: {id} ainda no editor");
        }
        let textos = h.painted_text().join("\n");
        assert!(!textos.lines().any(|l| l.trim() == "Escolher" || l.trim() == "Rejeitar"), "{nome}: marca ainda visível:\n{textos}");
    }
}

#[test]
fn recortar_v15_alca_arrasta_chips_e_cancelar_desfaz() {
    for (size, nome) in [([411.0, 914.0], "recortar-411x914"), ([360.0, 740.0], "recortar-360x740")] {
        let mut h = cena(size, "recortar");
        gravar_print(&h, nome);
        for id in ["chip:cropAspect:free", "chip:cropAspect:1x1", "button:cropApply", "button:cropCancel"] {
            let r = rect(&h, id);
            assert!(r.height() >= 48.0, "{nome}: {id} abaixo de 48dp: {r:?}");
        }
        let textos = h.painted_text().join("\n");
        for esperado in ["Livre", "Original", "1:1", "Aplicar", "Cancelar", "Recortar"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} em:\n{textos}");
        }
        let ativa = h.app.session.active().expect("foto ativa");
        let antes = h.app.session.develop_of(ativa).unwrap_or_default().crop.geometry.rect;

        // Dedo impreciso perto do canto inferior direito (18dp fora do
        // centro da alça — na v14 isso caía fora dos 12dp e virava
        // girar/mover) arrastando em diagonal pra dentro: o retângulo muda.
        let alca = rect(&h, "cropHandle:2");
        assert!(alca.width() >= 48.0, "{nome}: alvo da alça pequeno: {alca:?}");
        arrastar(&mut h, alca.center() + egui::vec2(18.0, 14.0), egui::vec2(-70.0, -52.0));
        let depois = h.app.session.develop_of(ativa).unwrap_or_default().crop.geometry.rect;
        assert!(
            depois.width() < antes.width() - 0.03 || depois.height() < antes.height() - 0.03,
            "{nome}: arrastar a alça não mudou o recorte: {antes:?} -> {depois:?}"
        );
        gravar_print(&h, &format!("{nome}-arrastado"));

        // Chip 1:1 trava a proporção quadrada.
        let chip = rect(&h, "chip:cropAspect:1x1");
        tocar(&mut h, chip.center());
        let aspecto = h.app.crop_tool_aspect().expect("proporção travada no 1:1");
        let razao = f64::from(aspecto.0) / f64::from(aspecto.1.max(1));
        assert!((razao - 1.0).abs() < 0.01, "{nome}: chip 1:1 não travou quadrado: {aspecto:?}");

        // Cancelar volta ao recorte da entrada e sai pro Editar.
        let cancelar = rect(&h, "button:cropCancel");
        tocar(&mut h, cancelar.center());
        let restaurado = h.app.session.develop_of(ativa).unwrap_or_default().crop.geometry.rect;
        assert!(
            (restaurado.width() - antes.width()).abs() < 0.02 && (restaurado.height() - antes.height()).abs() < 0.02,
            "{nome}: Cancelar não restaurou: {antes:?} -> {restaurado:?}"
        );
        assert_eq!(h.app.ui.right, RightPanel::Edit, "{nome}: Cancelar não voltou pro Editar");
    }
}

#[test]
fn escolher_fotos_v15_saiu_do_app_na_v16() {
    // v16: sem botão Escolher fotos na biblioteca, sem camada de
    // escolher/rejeitar deslizando.
    for (size, nome) in [([411.0, 914.0], "biblioteca-sem-escolher-411x914"), ([360.0, 740.0], "biblioteca-sem-escolher-360x740")] {
        let h = cena(size, "grade");
        gravar_print(&h, nome);
        assert!(!tem(&h, "button:choosePhotos"), "{nome}: botão Escolher fotos ainda na biblioteca");
        let textos = h.painted_text().join("\n");
        assert!(!textos.contains("Escolher fotos"), "{nome}: Escolher fotos ainda visível:\n{textos}");
    }
}
