//! Lightforge v21 (Anthony no A32, 2026-12-31 09:31, prints da folha
//! Editar): "arruma o arrastaaaaaar, eu tento arrastar mas ele nao
//! para... Ele nao para, só tem a trava automática".
//!
//! Era o snap das v19/v20: soltava numa altura intermediária e a
//! folha animava sozinha pra espiada/metade/expandida. Agora o
//! arrasto é livre 1:1 e para EXATAMENTE onde o dedo soltar — sem
//! snap, sem trava automática, sem animação pós-soltar, sem toque
//! curto alternando e sem botão Expandir/Recolher em tela nenhuma.
//! Só os limites mínimo (espiada) e máximo (expandida) seguram.
//! Com `LIGHTFORGE_PRINTS_DIR`, grava os prints de conferência.

use std::time::Duration;

use crate::headless::Headless;
use crate::state::{RightPanel, ViewMode};
use crate::{LightcraftApp, Services};

fn cena(size: [f32; 2], tela: &str) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.export_mobile = true;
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

/// Espera 1s de frames: qualquer snap/animação antiga já teria
/// fugido da altura soltada — se ficar, é porque não existe trava.
fn esperar(h: &mut Headless) {
    for _ in 0..60 {
        h.step();
    }
    h.settle(Duration::from_secs(5));
    h.step();
}

fn topo(h: &Headless) -> f32 {
    rect(h, "sheet:handle").top()
}

fn sem_botao(h: &Headless, onde: &str) {
    assert!(h.app.widgets.iter().all(|(id, _)| id != "sheet:expand"), "{onde}: botão Expandir ainda registrado");
    let textos = h.painted_text().join("\n");
    for proibido in ["Expandir", "Recolher"] {
        assert!(!textos.contains(proibido), "{onde}: texto {proibido:?} ainda na tela:\n{textos}");
    }
}

fn assert_ficou(h: &Headless, esperado: f32, onde: &str) {
    assert!((topo(h) - esperado).abs() <= 1.5, "{onde}: folha não ficou onde soltou: esperado topo {esperado}, está {}", topo(h));
}

#[test]
fn folha_v21_editor_solta_em_altura_intermediaria_e_fica() {
    // A cena dos prints do Anthony: folha Editar no celular retrato.
    let mut h = cena([411.0, 914.0], "editor");
    gravar_print(&h, "editor-411x914-inicial");
    sem_botao(&h, "editor inicial");
    let t0 = topo(&h);

    // Lento e diagonal até uma altura intermediária "quebrada"
    // (73dp, longe de qualquer âncora), segura e solta devagar:
    // fica nos 73dp, não volta pra metade nem sobe pra expandida.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 58.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=25 {
        mover(&mut h, de + egui::vec2(2.4 * passo as f32, -73.0 * passo as f32 / 25.0));
    }
    assert_ficou(&h, t0 - 73.0, "arrasto lento diagonal 1:1");
    gravar_print(&h, "editor-411x914-meio-arrasto");
    for _ in 0..8 {
        mover(&mut h, de + egui::vec2(60.0, -73.0));
    }
    soltar(&mut h, de + egui::vec2(60.0, -73.0));
    assert_ficou(&h, t0 - 73.0, "logo ao soltar devagar");
    esperar(&mut h);
    assert_ficou(&h, t0 - 73.0, "1s depois de soltar devagar");
    gravar_print(&h, "editor-411x914-intermediaria");
    sem_botao(&h, "editor intermediária");

    // Da altura intermediária, arrasta pra baixo 41dp e solta: fica
    // nos 32dp acima da metade inicial — a altura guardada é a nova
    // base, não a âncora.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.right() - 70.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=10 {
        mover(&mut h, de + egui::vec2(-3.0 * passo as f32, 4.1 * passo as f32));
    }
    soltar(&mut h, de + egui::vec2(-30.0, 41.0));
    esperar(&mut h);
    assert_ficou(&h, t0 - 32.0, "arrasto pra baixo da intermediária");

    // Rápido/diagonal (arremesso): 90dp em 3 frames param nos 90dp —
    // velocidade não joga mais a folha pra trava nenhuma.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x + 40.0, barra.center().y);
    pressionar(&mut h, de);
    for passo in 1..=3 {
        mover(&mut h, de + egui::vec2(-18.0 * passo as f32, -30.0 * passo as f32));
    }
    soltar(&mut h, de + egui::vec2(-54.0, -90.0));
    assert_ficou(&h, t0 - 122.0, "logo ao soltar o arremesso");
    esperar(&mut h);
    assert_ficou(&h, t0 - 122.0, "1s depois do arremesso");

    // Toque curto na alça: não alterna, não anima, não mexe.
    let barra = rect(&h, "sheet:handle");
    let toque_pos = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, toque_pos);
    soltar(&mut h, toque_pos);
    esperar(&mut h);
    assert_ficou(&h, t0 - 122.0, "toque curto na alça");
    sem_botao(&h, "editor fim");
}

#[test]
fn folha_v21_lote_unico_cancelamento_e_limites() {
    let mut h = cena([411.0, 914.0], "presets");
    let t0 = topo(&h);
    sem_botao(&h, "presets inicial");

    // Lote único num frame só (press+moves+release, aparelho lento),
    // diagonal, 137dp: para nos 137dp e fica.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.left() + 64.0, barra.center().y);
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    for passo in 1..=6 {
        let pos = de + egui::vec2(9.0 * passo as f32, -137.0 * passo as f32 / 6.0);
        h.events.push(toque(egui::TouchPhase::Move, pos));
        h.events.push(egui::Event::PointerMoved(pos));
    }
    let fim = de + egui::vec2(54.0, -137.0);
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    assert_ficou(&h, t0 - 137.0, "lote único logo ao soltar");
    esperar(&mut h);
    assert_ficou(&h, t0 - 137.0, "lote único 1s depois");

    // Cancelamento do sistema no meio do arrasto: fica onde estava,
    // sem fugir pra âncora.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(12.0, -57.0));
    assert_ficou(&h, t0 - 194.0, "meio do arrasto cancelado");
    h.events.push(toque(egui::TouchPhase::Cancel, de + egui::vec2(12.0, -57.0)));
    h.events.push(botao(de + egui::vec2(12.0, -57.0), false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    esperar(&mut h);
    assert_ficou(&h, t0 - 194.0, "depois do cancelamento");

    // Limite máximo: arrastar muito além do topo para no máximo e
    // fica; arrastar mais pra cima de lá não passa do máximo.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(0.0, -2000.0));
    let t_max = topo(&h);
    assert!(t_max < t0 - 194.0, "não subiu até o máximo: {t0} -> {t_max}");
    soltar(&mut h, de + egui::vec2(0.0, -2000.0));
    esperar(&mut h);
    assert_ficou(&h, t_max, "soltou além do máximo");
    gravar_print(&h, "presets-411x914-maximo");
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(20.0, -120.0));
    soltar(&mut h, de + egui::vec2(20.0, -120.0));
    esperar(&mut h);
    assert_ficou(&h, t_max, "arrasto além do máximo");

    // Limite mínimo: arrastar muito além do fundo para no mínimo e
    // fica; de lá, 33dp pra cima é altura livre de novo.
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(0.0, 2000.0));
    let t_min = topo(&h);
    assert!(t_min > t0, "não desceu até o mínimo: {t0} -> {t_min}");
    soltar(&mut h, de + egui::vec2(0.0, 2000.0));
    esperar(&mut h);
    assert_ficou(&h, t_min, "soltou além do mínimo");
    gravar_print(&h, "presets-411x914-minimo");
    let barra = rect(&h, "sheet:handle");
    let de = egui::pos2(barra.center().x, barra.center().y);
    pressionar(&mut h, de);
    mover(&mut h, de + egui::vec2(-15.0, -33.0));
    soltar(&mut h, de + egui::vec2(-15.0, -33.0));
    esperar(&mut h);
    assert_ficou(&h, t_min - 33.0, "33dp acima do mínimo");
    sem_botao(&h, "presets fim");
}

#[test]
fn folha_v21_prints_matriz() {
    for (size, nome, tela) in [
        ([411.0, 914.0], "editor-411x914", "editor"),
        ([360.0, 740.0], "editor-360x740", "editor"),
        ([914.0, 411.0], "editor-914x411", "editor"),
        ([800.0, 1280.0], "editor-tablet-retrato", "editor"),
        ([1280.0, 800.0], "editor-tablet-paisagem", "editor"),
        ([411.0, 914.0], "grade-411x914", "grade"),
        ([800.0, 1280.0], "grade-tablet-retrato", "grade"),
    ] {
        let h = cena(size, tela);
        gravar_print(&h, nome);
        // Onde há folha inferior, barra dentro da tela com alvo de
        // dedo e sem botão; paisagem usa painel lateral (sem folha).
        if let Some((_, barra)) = h.app.widgets.iter().rev().find(|(id, _)| id == "sheet:handle") {
            assert!(barra.height() >= 48.0, "{nome}: barra abaixo de 48dp: {barra:?}");
            assert!(barra.left() >= -0.5 && barra.right() <= size[0] + 0.5, "{nome}: barra cortada: {barra:?}");
            assert!(barra.bottom() <= size[1] + 0.5, "{nome}: barra fora da tela: {barra:?}");
            sem_botao(&h, nome);
        }
    }
}

fn tocar(h: &mut Headless, pos: egui::Pos2) {
    pressionar(h, pos);
    soltar(h, pos);
    h.step();
}

fn tocar_id(h: &mut Headless, id: &str) {
    let r = rect(h, id);
    tocar(h, r.center());
}

fn textos(h: &Headless) -> String {
    h.painted_text().join("\n")
}

#[test]
fn biblioteca_v21_acoes_selecionar_varias_compartilhar_e_excluir() {
    let mut h = cena([411.0, 914.0], "grade");
    gravar_print(&h, "biblioteca-411x914");
    // Topo nomeado e ações nomeadas visíveis, sem caçar menu escondido.
    let t = textos(&h);
    for esperado in ["Menu", "Pesquisar", "Filtros", "Selecionar", "Compartilhar", "Excluir", "Todas as fotos"] {
        assert!(t.contains(esperado), "biblioteca sem {esperado:?}:\n{t}");
    }
    // Sem nome de arquivo/hash sobre as miniaturas.
    for foto in h.app.session.catalog.photos() {
        let stem = foto.file_name.rsplit_once('.').map(|(n, _)| n).unwrap_or(&foto.file_name);
        assert!(!t.contains(stem), "nome {stem:?} vazando na grade:\n{t}");
    }
    sem_botao(&h, "biblioteca");
    let total = h.app.session.visible_shared().1.len();
    assert!(total >= 3, "demo com poucas fotos: {total}");
    assert_eq!(h.app.session.selected().len(), 1);

    // Selecionar: entra no modo, tocar noutra foto marca a segunda.
    tocar_id(&mut h, "biblioteca:selecionar");
    gravar_print(&h, "biblioteca-411x914-selecionando");
    let t = textos(&h);
    for esperado in ["Cancelar", "Todas", "Compartilhar (1)", "Excluir (1)"] {
        assert!(t.contains(esperado), "modo selecionar sem {esperado:?}:\n{t}");
    }
    let ids = h.app.session.visible_shared().1.clone();
    let segunda = rect(&h, &format!("thumb:{}", ids[1].0));
    tocar(&mut h, segunda.center());
    assert_eq!(h.app.session.selected().len(), 2, "tocar no modo selecionar não marcou a segunda");
    assert!(h.app.widgets.iter().any(|(id, _)| id == &format!("biblioteca:marca:{}", ids[1].0)), "marca visual da selecionada não registrada");
    // Tocar de novo desmarca.
    let segunda = rect(&h, &format!("thumb:{}", ids[1].0));
    tocar(&mut h, segunda.center());
    assert_eq!(h.app.session.selected().len(), 1, "tocar de novo não desmarcou");
    // Todas marca tudo que está visível; Cancelar sai do modo.
    tocar_id(&mut h, "biblioteca:todas");
    assert_eq!(h.app.session.selected().len(), total, "Todas não selecionou tudo");
    tocar_id(&mut h, "biblioteca:cancelar");
    assert!(textos(&h).contains("Selecionar"), "Cancelar não saiu do modo selecionar");

    // Compartilhar abre o formulário mobile já em Compartilhar.
    tocar_id(&mut h, "biblioteca:compartilhar");
    gravar_print(&h, "biblioteca-411x914-compartilhar");
    let t = textos(&h);
    assert!(t.contains("Compartilhar") && t.contains("Salvar na galeria"), "formulário de compartilhar não abriu:\n{t}");
    assert!(h.app.export_mobile_compartilhar, "não abriu na aba Compartilhar");
    tocar_id(&mut h, "button:dialogCancel");
    h.step();

    // Excluir pede confirmação sempre; cancelar não exclui nada.
    let antes = h.app.session.catalog.photos().filter(|p| !p.deleted).count();
    tocar_id(&mut h, "biblioteca:excluir");
    gravar_print(&h, "biblioteca-411x914-excluir-confirmacao");
    assert!(matches!(h.app.ui.dialog, Some(crate::state::Dialog::ConfirmDelete { .. })), "excluir sem confirmação: {:?}", h.app.ui.dialog);
    tocar_id(&mut h, "button:dialogCancel");
    h.step();
    assert_eq!(h.app.session.catalog.photos().filter(|p| !p.deleted).count(), antes, "cancelar a confirmação excluiu");
    // Confirmando, vai pra Excluídos recentemente (restaurável).
    tocar_id(&mut h, "biblioteca:excluir");
    tocar_id(&mut h, "button:dialogOk");
    h.settle(Duration::from_secs(5));
    h.step();
    let depois = h.app.session.catalog.photos().filter(|p| !p.deleted).count();
    assert!(depois < antes, "confirmar não excluiu: {antes} -> {depois}");
}

#[test]
fn biblioteca_v21_toque_longo_seleciona_e_pastas_humanas() {
    let mut h = cena([411.0, 914.0], "grade");
    // Painel Biblioteca (folha): fontes humanas e Álbuns, sem árvore
    // de caminho interno nem detalhe "catalogo".
    let t = textos(&h);
    for proibido in ["Este computador", "br.ferreira.lightforge", "originais", "catalogo", "Pastas"] {
        assert!(!t.contains(proibido), "painel ainda mostra {proibido:?}:\n{t}");
    }
    for esperado in ["Minhas fotos", "Todas as fotos", "Álbuns"] {
        assert!(t.contains(esperado), "painel sem {esperado:?}:\n{t}");
    }
    gravar_print(&h, "biblioteca-411x914-painel");

    // Toque longo numa foto entra no modo selecionar com ela marcada.
    let ids = h.app.session.visible_shared().1.clone();
    let alvo = rect(&h, &format!("thumb:{}", ids[2].0));
    pressionar(&mut h, alvo.center());
    for _ in 0..40 {
        h.step();
    }
    soltar(&mut h, alvo.center());
    h.step();
    assert!(textos(&h).contains("Cancelar"), "toque longo não entrou no modo selecionar:\n{}", textos(&h));
    assert!(h.app.session.selection.contains(ids[2]), "toque longo não marcou a foto");
    gravar_print(&h, "biblioteca-411x914-toque-longo");
}

#[test]
fn biblioteca_v21_prints_matriz() {
    for (size, nome) in [
        ([411.0, 914.0], "biblioteca-411x914"),
        ([360.0, 740.0], "biblioteca-360x740"),
        ([914.0, 411.0], "biblioteca-914x411"),
        ([800.0, 1280.0], "biblioteca-tablet-retrato"),
        ([1280.0, 800.0], "biblioteca-tablet-paisagem"),
    ] {
        let h = cena(size, "grade");
        gravar_print(&h, nome);
        for id in ["biblioteca:selecionar", "biblioteca:compartilhar", "biblioteca:excluir"] {
            let r = rect(&h, id);
            assert!(r.height() >= 48.0, "{nome}: {id} abaixo de 48dp: {r:?}");
            assert!(r.left() >= -0.5 && r.right() <= size[0] + 0.5, "{nome}: {id} cortado: {r:?}");
        }
        sem_botao(&h, nome);
    }
}
