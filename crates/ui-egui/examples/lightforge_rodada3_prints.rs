//! Prints headless da rodada 3 do Lightforge:
//!
//! 1. grade original alimentada por arquivos reais importados para uma
//!    biblioteca persistente em pasta temporária (`library.import` modo
//!    add, o mesmo caminho do catálogo copy-in do Android) — as fotos de
//!    prova são os prints da rodada 2, arquivos PNG reais no disco;
//! 2. escolher fotos deslizando (culling) ativo no detalhe original,
//!    celular retrato, com carimbo de deslize para a direita;
//! 3. culling ativo em paisagem de celular.
//!
//! Uso: `cargo run -p lightcraft-ui-egui --example lightforge_rodada3_prints -- <pasta-saida> <pasta-prints-rodada2>`
//! Não prova toque, Vulkan nem aparelho real.

use std::path::PathBuf;
use std::time::Duration;

use lightcraft_ui_egui::headless::Headless;
use lightcraft_ui_egui::state::ViewMode;
use lightcraft_ui_egui::{LightcraftApp, Services};

fn salvar(headless: &mut Headless, caminho: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let imagem = headless.snapshot(Duration::from_secs(90));
    let [largura, altura] = imagem.size;
    let mut rgba = Vec::with_capacity(largura * altura * 4);
    for pixel in &imagem.pixels {
        rgba.extend_from_slice(&pixel.to_array());
    }
    let encode = lightcraft_codecs::EncodeImage {
        width: largura as u32,
        height: altura as u32,
        channels: 4,
        samples: lightcraft_codecs::Samples::U8(&rgba),
    };
    let png = lightcraft_codecs::encode_png(&encode, &lightcraft_codecs::EncodeMeta::default())?;
    std::fs::write(caminho, &png)?;
    println!("{} ({}x{} px, {} bytes)", caminho.display(), largura, altura, png.len());
    headless.settle(Duration::from_secs(10));
    Ok(())
}

/// Sessão com biblioteca persistente temporária + fotos reais importadas
/// (mesma rota do Android: abrir biblioteca, importar arquivos do sandbox).
fn sessao_com_fotos_reais(
    fontes: &[PathBuf],
) -> Result<(lightcraft_engine::Session, PathBuf), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("lightforge-rodada3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let mut session = lightcraft_engine::Session::new().with_fs().with_system_clock();
    session.open_library(dir.join("catalogo"), false)?;
    let caminhos: Vec<String> =
        fontes.iter().map(|f| f.to_string_lossy().into_owned()).collect();
    let relatorio = session.execute(
        "library.import",
        &serde_json::json!({ "paths": caminhos, "mode": "add" }),
    )?;
    println!("import: {relatorio}");
    assert_eq!(
        session.visible().len(),
        fontes.len(),
        "todas as fotos reais na grade"
    );
    Ok((session, dir))
}

fn app(session: lightcraft_engine::Session, view: ViewMode) -> LightcraftApp {
    let mut app = LightcraftApp::new(session, Services { png: None, ..Default::default() });
    app.ui.language = lightcraft_ui_egui::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.ui.view = view;
    app
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let saida = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("prints-rodada3"));
    let rodada2 = std::env::args()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../prints-rodada2"));
    std::fs::create_dir_all(&saida)?;

    let mut fontes: Vec<PathBuf> = std::fs::read_dir(&rodada2)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    fontes.sort();
    assert!(!fontes.is_empty(), "sem prints da rodada 2 em {}", rodada2.display());

    // 1) Grade com as fotos importadas (celular pequeno, retrato).
    let (session, dir1) = sessao_com_fotos_reais(&fontes)?;
    let mut headless = Headless::new(app(session, ViewMode::PhotoGrid), [360.0, 740.0], 2.0);
    salvar(&mut headless, &saida.join("1-grade-catalogo-360x740.png"))?;
    drop(headless);
    let _ = std::fs::remove_dir_all(&dir1);

    // 2) Culling ativo + carimbo ESCOLHIDA (celular grande, retrato).
    let (session, dir2) = sessao_com_fotos_reais(&fontes)?;
    let mut headless = Headless::new(app(session, ViewMode::Detail), [412.0, 915.0], 2.0);
    headless.step();
    lightcraft_ui_egui::culling::preview_drag(&headless.view.ctx, 130.0);
    salvar(&mut headless, &saida.join("2-culling-retrato-412x915.png"))?;
    drop(headless);
    let _ = std::fs::remove_dir_all(&dir2);

    // 3) Culling ativo em paisagem (barra grande, sem deslize).
    let (session, dir3) = sessao_com_fotos_reais(&fontes)?;
    let mut headless = Headless::new(app(session, ViewMode::Detail), [915.0, 412.0], 2.0);
    headless.step();
    lightcraft_ui_egui::culling::set_active(&headless.view.ctx, true);
    salvar(&mut headless, &saida.join("3-culling-paisagem-915x412.png"))?;
    drop(headless);
    let _ = std::fs::remove_dir_all(&dir3);

    Ok(())
}
