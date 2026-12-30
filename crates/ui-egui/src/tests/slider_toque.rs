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
        // Inteiro na tela, acima da navegação inferior (716), com folga
        // pras bordas. Na v14 a Exposição já nasce visível (grupo Luz,
        // sem histograma/cabeçalho antes); antes ela vinha debaixo da
        // dobra e a roda abaixo trazia ela pra cá.
        if track.bottom() < 700.0 && track.top() > 120.0 {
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

/// Arrasto de dedo com trajetória livre: `passos` são deslocamentos
/// acumulados a partir de `start`. `lote_unico` entrega press, moves e
/// release num frame só — é o que acontece num aparelho lento (A32 com
/// foto real renderizando): o frame demora e os eventos do dedo chegam
/// todos juntos no frame seguinte.
fn arrastar_trajetoria(h: &mut Headless, start: egui::Pos2, passos: &[egui::Vec2], lote_unico: bool) {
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
    if !lote_unico {
        h.step();
    }
    let mut at = start;
    for passo in passos {
        at = start + *passo;
        h.events.push(toque(egui::TouchPhase::Move, at));
        h.events.push(egui::Event::PointerMoved(at));
        if !lote_unico {
            h.step();
        }
    }
    h.events.push(toque(egui::TouchPhase::End, at));
    h.events.push(botao(at, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    h.settle(SETTLE);
}

/// v14 (A32 do Anthony: "sliders NÃO funcionam", lab S8 provou o arrasto
/// preciso): o dedo real não arrasta em linha reta, rápido nem sempre no
/// centro do track — e num aparelho lento os eventos chegam em lote.
/// Cada trajetória tem que mudar o valor E o render, sem o painel rolar
/// junto. Antes da v14 o press no rótulo (acima do track) caía no
/// arrasto de fundo da rolagem e o slider nem começava.
#[test]
fn dedo_impreciso_diagonal_rapido_e_em_lote_mexe_o_slider() {
    // (nome, deslocamento inicial do press a partir do centro do track,
    // trajetória acumulada, lote único)
    let casos: &[(&str, egui::Vec2, &[egui::Vec2], bool)] = &[
        (
            "diagonal forte",
            egui::Vec2::ZERO,
            &[
                egui::vec2(12.0, 9.0),
                egui::vec2(24.0, 18.0),
                egui::vec2(36.0, 27.0),
                egui::vec2(48.0, 36.0),
                egui::vec2(60.0, 45.0),
                egui::vec2(72.0, 54.0),
                egui::vec2(84.0, 63.0),
                egui::vec2(96.0, 72.0),
            ],
            false,
        ),
        (
            "rápido, dois moves",
            egui::Vec2::ZERO,
            &[egui::vec2(45.0, 6.0), egui::vec2(90.0, 10.0)],
            false,
        ),
        (
            "lote único (frame lento)",
            egui::Vec2::ZERO,
            &[
                egui::vec2(15.0, 4.0),
                egui::vec2(35.0, 9.0),
                egui::vec2(60.0, 14.0),
                egui::vec2(90.0, 18.0),
            ],
            true,
        ),
        (
            "vertical primeiro, depois horizontal",
            egui::Vec2::ZERO,
            &[
                egui::vec2(2.0, 12.0),
                egui::vec2(4.0, 24.0),
                egui::vec2(20.0, 28.0),
                egui::vec2(40.0, 30.0),
                egui::vec2(65.0, 32.0),
                egui::vec2(90.0, 34.0),
            ],
            false,
        ),
    ];
    for (nome, inicio, passos, lote) in casos {
        let mut h = celular_editando();
        let track = exposicao_visivel(&mut h);
        let antes = valor(&h, "light.exposure");
        let pixels_antes = h.paint().pixels.clone();
        arrastar_trajetoria(&mut h, track.center() + *inicio, passos, *lote);
        let depois = valor(&h, "light.exposure");
        eprintln!("{nome}: {antes} -> {depois} (track {track:?})");
        assert!(depois > antes + 0.4, "{nome}: exposição não mexeu: {antes} -> {depois}");
        let track_depois = widget(&h, "slider:light.exposure");
        assert!(
            (track_depois.center().y - track.center().y).abs() < 3.0,
            "{nome}: painel rolou junto com o arrasto horizontal: {track:?} -> {track_depois:?}"
        );
        let pixels_depois = h.paint().pixels.clone();
        assert_ne!(pixels_antes, pixels_depois, "{nome}: render não mudou com o valor");
    }
    // Press no rótulo da linha (acima do track, onde o dedo pousa
    // cobrindo o thumb): arrastar na horizontal é o slider, não a
    // rolagem do painel.
    let mut h = celular_editando();
    let track = exposicao_visivel(&mut h);
    let rotulo = widget(&h, "sliderLabel:light.exposure");
    let antes = valor(&h, "light.exposure");
    let inicio = egui::pos2(track.center().x, rotulo.center().y);
    arrastar_trajetoria(
        &mut h,
        inicio,
        &[
            egui::vec2(15.0, 3.0),
            egui::vec2(35.0, 6.0),
            egui::vec2(60.0, 9.0),
            egui::vec2(90.0, 12.0),
        ],
        false,
    );
    let depois = valor(&h, "light.exposure");
    eprintln!("press no rótulo {inicio:?} (track {track:?}): {antes} -> {depois}");
    assert!(depois > antes + 0.4, "press no rótulo não pegou o slider: {antes} -> {depois}");
    let track_depois = widget(&h, "slider:light.exposure");
    assert!(
        (track_depois.center().y - track.center().y).abs() < 3.0,
        "press no rótulo rolou o painel: {track:?} -> {track_depois:?}"
    );
}

/// v14: arrasto vertical começando em cima do slider continua rolando o
/// painel (trava de direção: vertical rola, horizontal ajusta) — sem
/// mudar o valor.
#[test]
fn dedo_vertical_sobre_o_slider_rola_o_painel_sem_mudar_valor() {
    let mut h = celular_editando();
    let track = exposicao_visivel(&mut h);
    let antes = valor(&h, "light.exposure");
    arrastar_trajetoria(
        &mut h,
        track.center(),
        &[
            egui::vec2(2.0, -15.0),
            egui::vec2(3.0, -35.0),
            egui::vec2(4.0, -60.0),
            egui::vec2(5.0, -90.0),
            egui::vec2(6.0, -120.0),
        ],
        false,
    );
    let depois = valor(&h, "light.exposure");
    let track_depois = widget(&h, "slider:light.exposure");
    eprintln!("vertical: valor {antes} -> {depois}, track {track:?} -> {track_depois:?}");
    assert!((depois - antes).abs() < 0.05, "arrasto vertical mudou o valor: {antes} -> {depois}");
    assert!(
        track_depois.center().y < track.center().y - 30.0,
        "arrasto vertical não rolou o painel: {track:?} -> {track_depois:?}"
    );
}
