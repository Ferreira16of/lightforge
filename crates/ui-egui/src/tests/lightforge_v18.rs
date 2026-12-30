//! Lightforge v18 (Anthony 2026-12-30): exportar de verdade.
//!
//! Antes: o formulário de exportar era o do desktop (pasta/caminho) e o
//! cartão "Última foto" salvava/compartilhava o ORIGINAL da última
//! importada, sem ajuste nenhum. Agora: formulário mobile simples
//! (Original/Instagram/Stories/WhatsApp + galeria/compartilhar) e a
//! foto selecionada sai renderizada pelo engine, com os ajustes, sem
//! GPS/série. Estes testes provam o pixel: exposição pra cima tem de
//! clarear o arquivo exportado.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::headless::Headless;
use crate::state::{RightPanel, ViewMode};
use crate::{LightcraftApp, Services};

const T: Duration = Duration::from_secs(30);

/// Entregas capturadas do gancho de exportação (bytes, nome, compartilhar).
static ENTREGAS: Mutex<Vec<(Vec<u8>, String, bool)>> = Mutex::new(Vec::new());

fn capturar(resultado: Result<(Vec<u8>, String), String>, compartilhar: bool) {
    let (bytes, nome) = resultado.expect("export mobile não pode falhar neste teste");
    ENTREGAS.lock().unwrap().push((bytes, nome, compartilhar));
}

fn cena_exportar(size: [f32; 2]) -> Headless {
    crate::mobile_shell::set_export_hook(capturar);
    let mut app = LightcraftApp::new(
        lightcraft_engine::Session::with_demo(),
        Services { png: None, ..Default::default() },
    );
    app.ui.language = crate::i18n::Locale::PtBr;
    app.ui.settings.gpu = false;
    app.export_mobile = true;
    let primeira = app.session.visible_shared().1[0];
    app.session.selection = lightcraft_engine::Selection::single(primeira);
    app.ui.view = ViewMode::Detail;
    app.ui.right = RightPanel::Edit;
    let _ = app.run("dialog.export", json!({}));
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

fn esperar_entrega(n: usize) -> (Vec<u8>, String, bool) {
    let limite = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(entrega) = ENTREGAS.lock().unwrap().get(n).cloned() {
            return entrega;
        }
        assert!(Instant::now() < limite, "exportação {n} não entregou bytes ao host");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn brilho_medio(jpeg: &[u8]) -> f64 {
    let decodificada = lightcraft_codecs::decode(
        jpeg,
        lightcraft_codecs::DecodeOptions { max_size: None, max_pixels: 60_000_000 },
    )
    .expect("JPEG exportado decodifica");
    let pixels = decodificada.to_srgb8();
    assert!(!pixels.data.is_empty());
    let soma: u64 = pixels
        .data
        .iter()
        .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
        .sum();
    soma as f64 / (pixels.data.len() as f64 * 3.0)
}

fn sem_gps_nem_serie(jpeg: &[u8]) {
    let texto = String::from_utf8_lossy(jpeg);
    for proibido in ["Exif", "GPSLatitude", "GPSLongitude", "SerialNumber", "CameraOwnerName"] {
        assert!(!texto.contains(proibido), "exportado contém {proibido}");
    }
}

/// Formulário mobile nos 4 tamanhos: presets e destino visíveis e
/// dentro da tela; nada do formulário desktop (pasta/caminho/copiar).
#[test]
fn exportar_v18_formulario_mobile_sem_desktop() {
    for (size, nome) in [
        ([411.0, 914.0], "exportar-cel-grande-retrato"),
        ([914.0, 411.0], "exportar-cel-grande-paisagem"),
        ([800.0, 1280.0], "exportar-tablet-retrato"),
        ([1280.0, 800.0], "exportar-tablet-paisagem"),
    ] {
        let h = cena_exportar(size);
        gravar_print(&h, nome);
        let textos = h.painted_text().join("\n");
        for esperado in [
            "com os ajustes aplicados",
            "Original",
            "Instagram",
            "Stories",
            "WhatsApp",
            "Salvar na galeria",
            "Compartilhar",
            "sem localização (GPS)",
        ] {
            assert!(textos.contains(esperado), "{nome}: falta {esperado:?}\n{textos}");
        }
        for proibido in ["Pasta específica", "Mesma pasta", "Predefinição", "Copiar foto", "Subpasta"] {
            assert!(!textos.contains(proibido), "{nome}: formulário desktop vazou: {proibido:?}\n{textos}");
        }
        for id in [
            "export-mobile:preset-original",
            "export-mobile:preset-instagram",
            "export-mobile:preset-stories",
            "export-mobile:preset-whatsapp",
            "export-mobile:galeria",
            "export-mobile:compartilhar",
            "button:dialogCancel",
        ] {
            let rect = h
                .app
                .widgets
                .iter()
                .rev()
                .find(|(w, _)| w == id)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{nome}: {id} não registrado"));
            assert!(
                rect.left() >= -0.5
                    && rect.top() >= -0.5
                    && rect.right() <= size[0] + 0.5
                    && rect.bottom() <= size[1] + 0.5,
                "{nome}: {id} cortado fora de {size:?}: {rect:?}"
            );
            if id.starts_with("export-mobile:") {
                assert!(rect.height() >= 48.0, "{nome}: {id} pequeno pro dedo: {rect:?}");
            }
        }
    }
}

/// O arquivo exportado é a foto EDITADA: exposição +1,5 clareia o pixel
/// em relação ao export sem ajuste, nos dois destinos, sem GPS/série.
#[test]
fn exportar_v18_pixel_com_ajuste_e_sem_gps() {
    ENTREGAS.lock().unwrap().clear();
    let mut h = cena_exportar([411.0, 914.0]);
    // WhatsApp (1600px) pra render rápido; destino galeria (padrão).
    let r = h.request("ui.clickWidget", json!({"id": "export-mobile:preset-whatsapp"}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(Duration::from_secs(5));
    let r = h.request("ui.clickWidget", json!({"id": "export-mobile:galeria"}), T);
    assert_eq!(r["ok"], true, "{r}");
    let (antes, nome_antes, compartilhar_antes) = esperar_entrega(0);
    assert!(!compartilhar_antes, "padrão é galeria");
    assert!(nome_antes.ends_with("-editada.jpg"), "{nome_antes}");
    sem_gps_nem_serie(&antes);
    let brilho_antes = brilho_medio(&antes);

    // Ajuste de verdade na foto selecionada, depois exporta de novo
    // compartilhando.
    h.app
        .session
        .execute("develop.set", &json!({"control": "light.exposure", "value": 1.5}))
        .unwrap();
    let _ = h.app.run("dialog.export", json!({}));
    h.step();
    h.settle(Duration::from_secs(5));
    let r = h.request("ui.clickWidget", json!({"id": "export-mobile:compartilhar"}), T);
    assert_eq!(r["ok"], true, "{r}");
    let (depois, nome_depois, compartilhar_depois) = esperar_entrega(1);
    assert!(compartilhar_depois, "destino compartilhar atravessa o gancho");
    assert!(nome_depois.ends_with("-editada.jpg"), "{nome_depois}");
    sem_gps_nem_serie(&depois);
    let brilho_depois = brilho_medio(&depois);
    assert_ne!(antes, depois, "ajuste tem de mudar o arquivo exportado");
    assert!(
        brilho_depois > brilho_antes * 1.1,
        "exposição +1,5 tem de clarear: antes {brilho_antes:.1}, depois {brilho_depois:.1}"
    );
    println!("brilho antes {brilho_antes:.1} depois {brilho_depois:.1}");
}
