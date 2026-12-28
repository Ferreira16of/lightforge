//! Prints headless da UI ORIGINAL do LightCraft (LightcraftApp + engine,
//! biblioteca demo do próprio app só para a foto de prova) nos 6 casos do
//! `mobile_layout`: celular pequeno/grande, paisagem, tablet retrato/
//! paisagem e janela dividida. É a conferência visual do front responsivo:
//! mesmos painéis/controles/nomes do original, só o arranjo muda.
//!
//! Uso: `cargo run -p lightcraft-ui-egui --example mobile_shell_prints -- <pasta>`
//! Não prova toque, Vulkan nem aparelho real.

use std::path::PathBuf;
use std::time::Duration;

use lightcraft_ui_egui::headless::Headless;
use lightcraft_ui_egui::state::ViewMode;
use lightcraft_ui_egui::{LightcraftApp, Services};

struct Caso {
    arquivo: &'static str,
    tamanho_dp: [f32; 2],
    escala: f32,
    detalhe: bool,
}

const CASOS: [Caso; 6] = [
    Caso { arquivo: "1-celular-pequeno-retrato-360x740-grade.png", tamanho_dp: [360.0, 740.0], escala: 2.0, detalhe: false },
    Caso { arquivo: "2-celular-grande-retrato-412x915-detalhe.png", tamanho_dp: [412.0, 915.0], escala: 2.0, detalhe: true },
    Caso { arquivo: "3-celular-paisagem-915x412-detalhe.png", tamanho_dp: [915.0, 412.0], escala: 2.0, detalhe: true },
    Caso { arquivo: "4-tablet-retrato-800x1280-detalhe.png", tamanho_dp: [800.0, 1280.0], escala: 1.5, detalhe: true },
    Caso { arquivo: "5-tablet-paisagem-1280x800-detalhe.png", tamanho_dp: [1280.0, 800.0], escala: 1.5, detalhe: true },
    Caso { arquivo: "6-janela-dividida-412x450-detalhe.png", tamanho_dp: [412.0, 450.0], escala: 2.0, detalhe: true },
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let saida = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("prints-rodada2"));
    std::fs::create_dir_all(&saida)?;

    for caso in &CASOS {
        let services = Services { png: None, ..Default::default() };
        let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), services);
        app.ui.language = lightcraft_ui_egui::i18n::Locale::PtBr;
        app.ui.settings.gpu = false;
        app.ui.view = if caso.detalhe { ViewMode::Detail } else { ViewMode::PhotoGrid };
        let mut headless = Headless::new(app, caso.tamanho_dp, caso.escala);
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
        let caminho = saida.join(caso.arquivo);
        std::fs::write(&caminho, &png)?;
        println!("{} ({}x{} px, {} bytes)", caminho.display(), largura, altura, png.len());
        headless.settle(Duration::from_secs(10));
    }
    Ok(())
}
