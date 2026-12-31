//! Lightforge v16 (Anthony no A32, 2026-12-30): "Melhora esse
//! 3 pontinhos e tira qlqr coisa de avaliar" + "esse ngc eu nn sei,
//! se ele for pra arrastar nn ta funcionando" (barrinha acima de
//! Predefinições).
//!
//! - Menu do celular é folha mobile com linhas grandes e só ações
//!   úteis no telefone — nada de Arquivo/Editar/Exibir/Foto/Janela/
//!   Ajuda, nada de atalho de teclado, nada de avaliar.
//! - Avaliar some da UI mobile inteira (biblioteca, editor,
//!   Predefinições, filtros, menu): sem estrela, sem Escolher/
//!   Rejeitar, sem Escolher fotos. O modelo/catálogo não muda.
//! - A folha das Predefinições arrasta com dedo impreciso/diagonal
//!   E com o lote de um frame só (press+moves+release juntos, como
//!   um aparelho lento entrega) — era esse lote que matava o
//!   arrasto no A32 enquanto o teste frame-a-frame passava.
//! Com `LIGHTFORGE_PRINTS_DIR`, grava os prints de conferência.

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
    let primeira = app.session.visible_shared().1[0];
    app.session.selection = lightcraft_engine::Selection::single(primeira);
    // Foto COM avaliação/marca gravadas: a UI não pode mostrá-las,
    // mas o dado continua no catálogo (não quebrar biblioteca antiga).
    let _ = app.run("photo.rate", json!({"rating": 4}));
    let _ = app.run("photo.flag", json!({"flag": "pick"}));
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
        "presets" => {
            app.ui.view = ViewMode::Detail;
            app.ui.right = RightPanel::None;
            app.ui.presets = true;
            app.ui.left_panel = false;
        }
        "filtros" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
            app.ui.filter_bar = true;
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

/// Arrasto frame a frame, diagonal (dedo impreciso).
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

/// Arrasto em LOTE ÚNICO: press + moves diagonais + release caem no
/// mesmo frame, como um aparelho lento (A32) entrega quando o quadro
/// demora. Foi assim que a barrinha "não funcionava" no dedo dele
/// enquanto o teste frame-a-frame da v15 passava.
fn arrastar_lote_unico(h: &mut Headless, de: egui::Pos2, delta: egui::Vec2) {
    h.events.push(toque(egui::TouchPhase::Start, de));
    h.events.push(egui::Event::PointerMoved(de));
    h.events.push(botao(de, true));
    for passo in 1..=6 {
        let pos = de + delta * (passo as f32 / 6.0);
        h.events.push(toque(egui::TouchPhase::Move, pos));
        h.events.push(egui::Event::PointerMoved(pos));
    }
    let fim = de + delta;
    h.events.push(toque(egui::TouchPhase::End, fim));
    h.events.push(botao(fim, false));
    h.events.push(egui::Event::PointerGone);
    h.step();
    h.settle(Duration::from_secs(5));
    h.step();
}

/// Varredura: nenhum texto pintado nem widget de avaliar.
fn sem_avaliar(h: &Headless, onde: &str) {
    let textos = h.painted_text().join("\n");
    for proibido in [
        "Avaliação",
        "Definir avaliação",
        "Definir marcação",
        "Escolher fotos",
        "Escolhidas",
        "Rejeitadas",
        "Sem marcação",
        "★",
    ] {
        assert!(!textos.contains(proibido), "{onde}: {proibido:?} ainda visível em:\n{textos}");
    }
    // "Escolher"/"Rejeitar" sozinhos (botões de marca) também somem.
    for linha in textos.lines() {
        let linha = linha.trim();
        assert!(linha != "Escolher" && linha != "Rejeitar", "{onde}: botão {linha:?} ainda visível em:\n{textos}");
    }
    for (id, _) in &h.app.widgets {
        assert!(
            !id.starts_with("star:") && !id.starts_with("flag:") && !id.contains("choosePhotos") && !id.starts_with("filter:star"),
            "{onde}: widget de avaliar ainda registrado: {id}"
        );
    }
}

#[test]
fn menu_v16_mobile_linhas_grandes_sem_desktop_sem_avaliar() {
    for (size, nome) in [([411.0, 914.0], "menu-411x914"), ([360.0, 740.0], "menu-360x740")] {
        let mut h = cena(size, "grade");
        let menu = rect(&h, "menu:all");
        tocar(&mut h, menu.center());
        gravar_print(&h, nome);
        let textos = h.painted_text().join("\n");
        for esperado in ["Importar fotos", "Exportar foto", "Desfazer", "Novo álbum", "Configurações", "Sobre"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?} no menu em:\n{textos}");
        }
        for proibido in ["Arquivo", "Exibir", "Janela", "Ajuda", "Ctrl", "Shift", "⌘"] {
            assert!(!textos.lines().any(|l| l.trim() == proibido), "{nome}: {proibido:?} desktop no menu em:\n{textos}");
        }
        assert!(!textos.contains("Ctrl+"), "{nome}: atalho de teclado no menu em:\n{textos}");
        sem_avaliar(&h, nome);
        // Linhas grandes de dedo, dentro da tela.
        for id in ["menu-mobile:import", "menu-mobile:export", "menu-mobile:settings", "menu-mobile:about"] {
            let r = rect(&h, id);
            assert!(r.height() >= 52.0, "{nome}: {id} abaixo de 52dp: {r:?}");
            assert!(r.left() >= -0.5 && r.right() <= size[0] + 0.5, "{nome}: {id} cortado: {r:?}");
            assert!(r.bottom() <= size[1] + 0.5, "{nome}: {id} fora da tela: {r:?}");
        }
        // Tocar numa linha faz a ação (Configurações abre) e fecha o menu.
        let config = rect(&h, "menu-mobile:settings");
        tocar(&mut h, config.center() + egui::vec2(30.0, 8.0));
        assert!(
            h.app.ui.dialog.is_some(),
            "{nome}: Configurações não abriu diálogo (toast={:?}, textos={:?})",
            h.app.ui.toast,
            h.painted_text()
        );
    }
}

#[test]
fn sem_avaliar_v16_biblioteca_editor_presets_filtros() {
    for (size, sufixo) in [([411.0, 914.0], "411x914"), ([360.0, 740.0], "360x740")] {
        for tela in ["grade", "editor", "presets", "filtros"] {
            let h = cena(size, tela);
            gravar_print(&h, &format!("{tela}-{sufixo}"));
            sem_avaliar(&h, &format!("{tela}-{sufixo}"));
            // O dado antigo continua no catálogo, só a UI sumiu.
            let ativa = h.app.session.active().expect("foto ativa");
            let foto = h.app.session.catalog.photo(ativa).unwrap();
            assert_eq!(foto.rating, 4, "{tela}-{sufixo}: avaliação gravada foi apagada do catálogo");
            assert_eq!(foto.flag, lightcraft_catalog::Flag::Pick, "{tela}-{sufixo}: marca gravada foi apagada");
        }
    }
}

#[test]
fn folha_presets_v16_arrasta_lote_unico_e_diagonal() {
    for (size, nome) in [([411.0, 914.0], "presets-411x914"), ([360.0, 740.0], "presets-360x740")] {
        let mut h = cena(size, "presets");
        gravar_print(&h, &format!("{nome}-recolhida"));
        let barra = rect(&h, "sheet:handle");
        assert!(barra.height() >= 48.0, "{nome}: barra da folha abaixo de 48dp: {barra:?}");
        let textos = h.painted_text().join("\n");
        assert!(textos.contains("Predefinições"), "{nome}: folha não diz Predefinições em:\n{textos}");
        // v20: sem botão Expandir/Recolher — só arrastar.
        assert!(!textos.contains("Expandir") && !textos.contains("Recolher"), "{nome}: botão da folha voltou em:\n{textos}");
        assert!(textos.contains("Arraste"), "{nome}: barrinha continua muda (sem dizer que arrasta) em:\n{textos}");
        let topo_antes = barra.top();

        // Lote único diagonal pra cima, press na barrinha (centro).
        let centro = egui::pos2(barra.center().x + 14.0, barra.top() + 10.0);
        arrastar_lote_unico(&mut h, centro, egui::vec2(38.0, -160.0));
        let barra_expandida = rect(&h, "sheet:handle");
        gravar_print(&h, &format!("{nome}-expandida"));
        assert!(
            barra_expandida.top() < topo_antes - 80.0,
            "{nome}: arrasto em lote único não expandiu a folha das Predefinições: topo {topo_antes} -> {}",
            barra_expandida.top()
        );
        let textos = h.painted_text().join("\n");
        assert!(!textos.contains("Recolher"), "{nome}: Recolher voltou:\n{textos}");

        // Diagonal frame a frame pra baixo recolhe.
        arrastar(&mut h, egui::pos2(barra_expandida.left() + 64.0, barra_expandida.center().y), egui::vec2(-30.0, 180.0));
        let barra_recolhida = rect(&h, "sheet:handle");
        assert!(
            barra_recolhida.top() > barra_expandida.top() + 80.0,
            "{nome}: arrastar pra baixo não recolheu: {} -> {}",
            barra_expandida.top(),
            barra_recolhida.top()
        );

        // Espera a guarda anti-clique-sintético do arrasto anterior passar.
        for _ in 0..30 {
            h.step();
        }
        // Toque curto na alça continua o caminho sem gesto (v20,
        // sem botão: a barra inteira arrasta e o toque alterna).
        let barra_toque = rect(&h, "sheet:handle");
        assert!(barra_toque.height() >= 48.0, "{nome}: barra da folha abaixo de 48dp: {barra_toque:?}");
        tocar(&mut h, egui::pos2(barra_toque.right() - 60.0, barra_toque.center().y));
        let barra_botao = rect(&h, "sheet:handle");
        assert!(barra_botao.top() < barra_recolhida.top() - 80.0, "{nome}: toque na alça não expandiu");
    }
}
