//! Lightforge v17 (Anthony 2026-12-30): auditoria completa — cada
//! página/botão, liso, matriz celular pequeno/grande retrato+paisagem
//! e tablet retrato+paisagem, nada cortado/sobreposto.

use std::time::Duration;

use serde_json::json;

use crate::headless::Headless;
use crate::state::{RightPanel, ViewMode};
use crate::{LightcraftApp, Services};

const TAMANHOS: [([f32; 2], &str); 6] = [
    ([360.0, 740.0], "cel-pequeno-retrato"),
    ([740.0, 360.0], "cel-pequeno-paisagem"),
    ([411.0, 914.0], "cel-grande-retrato"),
    ([914.0, 411.0], "cel-grande-paisagem"),
    ([800.0, 1280.0], "tablet-retrato"),
    ([1280.0, 800.0], "tablet-paisagem"),
];

fn cena(size: [f32; 2], tela: &str) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.ui.left_panel = true;
    let primeira = app.session.visible_shared().1[0];
    app.session.selection = lightcraft_engine::Selection::single(primeira);
    match tela {
        "grade" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
        }
        "filtros" => {
            app.ui.view = ViewMode::PhotoGrid;
            app.ui.right = RightPanel::None;
            app.ui.filter_bar = true;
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
        crate::docking::set_mobile_panel(&h.view.ctx, Some(crate::docking::Panel::Presets));
    }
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

fn dentro(r: egui::Rect, size: [f32; 2], id: &str) {
    assert!(
        r.left() >= -0.5 && r.top() >= -0.5 && r.right() <= size[0] + 0.5 && r.bottom() <= size[1] + 0.5,
        "{id} cortado fora de {size:?}: {r:?}"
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

/// Matriz v17: navegação inteira dentro da tela nos 6 tamanhos —
/// retrato nav inferior, paisagem rail rotulado (tablet inclusive,
/// que antes caía na tira muda do desktop).
#[test]
fn matriz_v17_navegacao_inteira_todos_tamanhos() {
    for (size, nome) in TAMANHOS {
        let h = cena(size, "editor");
        gravar_print(&h, &format!("editor-{nome}"));
        let prefixo = if size[1] >= size[0] { "bottomnav" } else { "railnav" };
        for id in ["library", "presets", "edit", "crop", "masking", "more"] {
            dentro(rect(&h, &format!("{prefixo}:{id}")), size, &format!("{nome} {id}"));
        }
        let textos = h.painted_text().join("\n");
        for esperado in ["Biblioteca", "Estilos", "Editar", "Recortar", "Máscara", "Mais"] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?}\n{textos}");
        }
    }
}

/// Filtros v17: nenhum controle nasce fora da tela no celular
/// (antes Editadas/Originais/Salvar/Limpar cortavam em 411dp).
#[test]
fn filtros_v17_nada_fora_da_tela() {
    for (size, nome) in [([411.0, 914.0], "411"), ([360.0, 740.0], "360")] {
        let h = cena(size, "filtros");
        gravar_print(&h, &format!("filtros-{nome}"));
        for (id, r) in h.app.widgets.iter().filter(|(id, _)| {
            id.starts_with("dropdown:") || id.starts_with("filter:") || id.starts_with("button:filter")
        }) {
            dentro(*r, size, &format!("filtros {nome} {id}"));
        }
        let textos = h.painted_text().join("\n");
        assert!(!textos.contains("Missing"), "inglês vazando nos filtros:\n{textos}");
    }
}

/// Folha Mais v17 em paisagem: todas as linhas dentro da tela
/// (2 colunas; antes Exportar/Configurações estouravam a folha).
#[test]
fn mais_v17_paisagem_todas_linhas_dentro() {
    for (size, nome) in [([914.0, 411.0], "cel-paisagem"), ([1280.0, 800.0], "tablet-paisagem"), ([411.0, 914.0], "retrato")] {
        let h = cena(size, "mais");
        gravar_print(&h, &format!("mais-{nome}"));
        for id in ["more:remove", "more:redeye", "more:versions", "more:activity", "more:keywords", "more:info", "more:export", "more:settings", "more:about"] {
            dentro(rect(&h, id), size, &format!("{nome} {id}"));
        }
    }
}

/// Prints de cada página principal em cada tamanho da matriz.
/// Rodar com LIGHTFORGE_PRINTS_DIR=<pasta> --ignored.
#[test]
#[ignore = "prints visuais: rodar com LIGHTFORGE_PRINTS_DIR"]
fn prints_v17_matriz_completa() {
    for (size, nome) in TAMANHOS {
        for tela in ["grade", "filtros", "editor", "presets", "recortar", "mascaras", "mais", "exportar"] {
            let h = cena(size, tela);
            gravar_print(&h, &format!("{tela}-{nome}"));
            println!("{tela}-{nome} ok");
        }
    }
}
