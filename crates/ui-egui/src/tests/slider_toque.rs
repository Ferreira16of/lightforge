//! Lightforge v12 (A32 do Anthony): "sliders sequer se mexem". O dedo arrasta
//! o slider de Exposição no painel Editar em tamanho de celular (folha
//! inferior, sem hover antes do press), na sequência que o egui-winit +
//! `normalizar_toque` entregam, e o valor no catálogo tem que mudar — no
//! centro do track e com a imprecisão normal de um dedo (alvo ≥48dp).

use std::time::Duration;

use serde_json::json;

use crate::headless::Headless;
use crate::{LightcraftApp, Services};

const T: Duration = Duration::from_secs(20);
const SETTLE: Duration = Duration::from_secs(120);

fn celular_editando() -> Headless {
    let app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    // A32 em retrato: ~360x780 dp.
    let mut h = Headless::new(app, [360.0, 780.0], 2.75);
    let id = h.app.session.visible_cloned()[0].0;
    assert_eq!(h.request("engine.execute", json!({"command": "library.select", "params": {"ids": [id]}}), T)["ok"], true);
    assert_eq!(h.request("ui.set", json!({"view": "detail", "right": "edit"}), T)["ok"], true);
    h.app.ui.open_sections = vec!["light".to_string()];
    h.settle(SETTLE);
    h
}

fn widget(h: &Headless, id: &str) -> egui::Rect {
    h.app.widgets.iter().rev().find(|(w, _)| w == id).map(|(_, r)| *r).unwrap_or_else(|| panic!("no widget {id}: {:?}", h.app.widgets.iter().map(|(w, _)| w).collect::<Vec<_>>()))
}

fn valor(h: &Headless, control: &str) -> f64 {
    let id = h.app.session.selection.active.unwrap();
    lightcraft_develop::controls::get(&h.app.session.develop_of(id).unwrap_or_default(), control).unwrap()
}

/// Um arrasto de dedo: press em `start`, 8 moves até +80dp em x (com deriva
/// vertical), release. Cada evento num frame, como o host entrega.
fn arrastar_dedo(h: &mut Headless, start: egui::Pos2) {
    let toque = |phase: egui::TouchPhase, pos: egui::Pos2| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(0),
        phase,
        pos,
        force: None,
    };
    let botao = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.events.push(toque(egui::TouchPhase::Start, start));
    h.events.push(egui::Event::PointerMoved(start));
    h.events.push(botao(start, true));
    h.step();
    let mut at = start;
    for step in 1..=8 {
        at = start + egui::vec2(10.0 * step as f32, step as f32);
        h.events.push(toque(egui::TouchPhase::Move, at));
        h.events.push(egui::Event::PointerMoved(at));
        h.step();
    }
    h.events.push(toque(egui::TouchPhase::End, at));
    h.events.push(botao(at, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    h.settle(SETTLE);
}

/// Rola o painel até o slider de Exposição estar visível na folha, como o
/// Anthony faz antes de arrastar (sem isso ele nasce abaixo da dobra).
fn exposicao_visivel(h: &mut Headless) -> egui::Rect {
    for _ in 0..16 {
        let track = widget(h, "slider:light.exposure");
        // Dentro da janela de rolagem do painel (450–716, acima da
        // navegação inferior), com folga pras bordas.
        if track.center().y < 680.0 && track.center().y > 500.0 {
            // Dedo saiu da tela depois de rolar: sem hover antes do press.
            h.events.push(egui::Event::PointerGone);
            for _ in 0..10 {
                h.step();
            }
            return widget(h, "slider:light.exposure");
        }
        h.events.push(egui::Event::PointerMoved(egui::pos2(180.0, 640.0)));
        h.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -110.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        h.settle(SETTLE);
    }
    widget(h, "slider:light.exposure")
}

#[test]
fn dedo_arrasta_exposicao_no_celular_e_o_valor_muda() {
    let mut h = celular_editando();
    let track = exposicao_visivel(&mut h);
    assert!(track.center().y < 780.0, "slider fora da tela: {track:?}");
    let thumb = widget(&h, "sliderThumb:light.exposure");
    let rotulo = widget(&h, "sliderLabel:light.exposure");
    let numero = widget(&h, "sliderValue:light.exposure");
    eprintln!("track={track:?} thumb={thumb:?} rotulo={rotulo:?} valor={numero:?} exposicao={}", valor(&h, "light.exposure"));
    assert!(track.height() >= 48.0, "alvo do track menor que 48dp: {track:?}");
    let antes = valor(&h, "light.exposure");
    arrastar_dedo(&mut h, track.center());
    let depois = valor(&h, "light.exposure");
    eprintln!("centro do track: {antes} -> {depois}");
    assert!(depois > antes + 0.5, "dedo no centro do track não mexeu a exposição: {antes} -> {depois}");
    // O arrasto horizontal não rolou o painel junto e o thumb andou.
    let track_depois = widget(&h, "slider:light.exposure");
    assert!((track_depois.center().y - track.center().y).abs() < 2.0, "painel rolou junto: {track:?} -> {track_depois:?}");
    let thumb_depois = widget(&h, "sliderThumb:light.exposure");
    assert!(thumb_depois.center().x > thumb.center().x + 20.0, "thumb não andou: {thumb:?} -> {thumb_depois:?}");
}

#[test]
fn dedo_impreciso_ainda_pega_o_slider_no_celular() {
    // Alvo de toque ≥48dp: press até ~20dp acima/abaixo do centro do track
    // (dedo cobrindo o thumb) ainda é o slider, não o painel rolando.
    for dy in [-20.0f32, 20.0] {
        let mut h = celular_editando();
        let track = exposicao_visivel(&mut h);
        assert!(track.center().y < 780.0, "slider fora da tela: {track:?}");
        let antes = valor(&h, "light.exposure");
        arrastar_dedo(&mut h, track.center() + egui::vec2(0.0, dy));
        let depois = valor(&h, "light.exposure");
        eprintln!("dy={dy}: {antes} -> {depois} (track {track:?})");
        assert!(depois > antes + 0.5, "dedo {dy}dp do centro não pegou o slider: {antes} -> {depois}");
    }
}
