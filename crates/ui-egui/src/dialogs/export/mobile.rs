//! Exportar mobile do Lightforge (v18): formulário simples de celular.
//!
//! O que era: o diálogo de exportar do desktop (formato, espaço de cor,
//! pasta específica, caminho, subpasta, nome com marcadores) aberto no
//! celular, escrevendo numa pasta que o Android nem mostra direito — e,
//! fora dele, o cartão "Última foto" salvando/compartilhando o ORIGINAL
//! da última importada, sem nenhum ajuste, como se fosse a foto editada.
//!
//! O que é: uma coisa por vez. A foto selecionada/aberta, com os ajustes
//! aplicados pelo engine (`lightcraft_engine::export::prepare_batch` +
//! `PreparedExport::run`, o mesmo render do export desktop), sai em
//! JPEG sem GPS nem número de série para a galeria
//! (Pictures/Lightforge, via ponte do host) ou para a folha de
//! compartilhar. Quatro tamanhos que fazem sentido no celular —
//! Original, Instagram, Stories, WhatsApp — e nenhum campo de
//! pasta/caminho. Sem host registrado (desktop), recusa: nunca cai
//! calado no caminho de pasta.

use lightcraft_engine::export::{
    ExportFormat, ExportOptions, MetadataPolicy, Resize, ResizeMode, SharpenFor,
};
use serde_json::{Value, json};

use super::super::LightcraftApp;
use crate::state::Dialog;

/// Um tamanho de saída do formulário mobile.
pub(crate) struct PresetMobile {
    pub id: &'static str,
    pub nome: &'static str,
    pub detalhe: &'static str,
}

pub(crate) const PRESETS: [PresetMobile; 4] = [
    PresetMobile {
        id: "original",
        nome: "Original",
        detalhe: "Tamanho total, qualidade máxima",
    },
    PresetMobile {
        id: "instagram",
        nome: "Instagram",
        detalhe: "Cabe em 1080 × 1350, sem cortar a foto",
    },
    PresetMobile {
        id: "stories",
        nome: "Stories",
        detalhe: "Cabe em 1080 × 1920, sem cortar a foto",
    },
    PresetMobile {
        id: "whatsapp",
        nome: "WhatsApp",
        detalhe: "1600 px no lado maior, leve pra conversa",
    },
];

/// As opções de exportação de um preset mobile: sempre JPEG renderizado
/// com os ajustes, sRGB, sem metadado nenhum (sem GPS, sem série, sem
/// câmera) e sem marca d'água herdada de um preset desktop antigo.
pub(crate) fn opcoes_do_preset(id: &str) -> (ExportOptions, bool, Resize) {
    let mut opts = ExportOptions {
        format: ExportFormat::Jpeg,
        metadata: MetadataPolicy::None,
        remove_location: true,
        watermark: None,
        rights: None,
        hdr: false,
        limit_kb: None,
        naming: "{name}-editada".to_string(),
        ..ExportOptions::default()
    };
    // Os tamanhos sociais vêm da fonte única do engine
    // (`export::social`), a mesma dos presets embutidos.
    let social = |id_social: &str| {
        lightcraft_engine::export::social_presets()
            .into_iter()
            .find(|p| p.id == id_social)
            .map(|p| p.options())
    };
    match id {
        "instagram" => {
            if let Some(s) = social("instagram-feed-4x5") {
                opts.quality = s.quality;
                opts.sharpen = s.sharpen;
                let resize = s.resize.unwrap_or_default();
                return (opts, false, resize);
            }
            opts.quality = 90;
            opts.sharpen = SharpenFor::Screen;
            (opts, false, Resize { mode: ResizeMode::WidthHeight, value: 1080.0, height: 1350, dont_enlarge: true })
        }
        "stories" => {
            if let Some(s) = social("instagram-story") {
                opts.quality = s.quality;
                opts.sharpen = s.sharpen;
                let resize = s.resize.unwrap_or_default();
                return (opts, false, resize);
            }
            opts.quality = 90;
            opts.sharpen = SharpenFor::Screen;
            (opts, false, Resize { mode: ResizeMode::WidthHeight, value: 1080.0, height: 1920, dont_enlarge: true })
        }
        "whatsapp" => {
            if let Some(s) = social("whatsapp-photo") {
                opts.quality = s.quality;
                opts.sharpen = s.sharpen;
                let resize = s.resize.unwrap_or_default();
                return (opts, false, resize);
            }
            opts.quality = 85;
            opts.sharpen = SharpenFor::Screen;
            (opts, false, Resize::long_edge(1600))
        }
        _ => {
            opts.quality = 95;
            (opts, true, Resize::default())
        }
    }
}

/// Aplica o preset ao rascunho do diálogo (e lembra a escolha).
pub(crate) fn aplicar_preset(app: &mut LightcraftApp, dlg: &mut Dialog, id: &str) {
    let Dialog::Export { opts, full_size, resize, limit_kb, .. } = dlg else { return };
    let (novas, cheio, tamanho) = opcoes_do_preset(id);
    *opts = novas;
    *full_size = cheio;
    *resize = tamanho;
    *limit_kb = 0;
    app.export_mobile_preset = id.to_string();
}

/// Qual preset o rascunho atual representa (pelo tamanho escolhido).
fn preset_atual(app: &LightcraftApp) -> &'static str {
    PRESETS
        .iter()
        .find(|p| p.id == app.export_mobile_preset)
        .map_or("original", |p| p.id)
}

/// Um cartão de preset (56dp, alvo de dedo). `true` = tocado.
fn cartao_preset(ui: &mut egui::Ui, preset: &PresetMobile, selecionado: bool, largura: f32) -> bool {
    let altura = if ui.ctx().content_rect().height() < 500.0 { 52.0 } else { 56.0 };
    let (rect, resposta) = ui.allocate_exact_size(egui::vec2(largura, altura), egui::Sense::click());
    let fundo = if selecionado {
        egui::Color32::from_rgb(0x3A, 0x22, 0x0A)
    } else {
        egui::Color32::from_rgb(0x1D, 0x1D, 0x24)
    };
    let borda = if selecionado {
        egui::Color32::from_rgb(0xFF, 0x6A, 0x00)
    } else {
        egui::Color32::from_rgb(0x2E, 0x2E, 0x38)
    };
    ui.painter().rect(
        rect,
        12.0,
        fundo,
        egui::Stroke::new(if selecionado { 2.0 } else { 1.0 }, borda),
        egui::StrokeKind::Inside,
    );
    let texto_x = rect.left() + 16.0;
    ui.painter().text(
        egui::pos2(texto_x, rect.top() + 10.0),
        egui::Align2::LEFT_TOP,
        preset.nome,
        egui::FontId::proportional(16.0),
        egui::Color32::from_rgb(0xF2, 0xF2, 0xF5),
    );
    ui.painter().text(
        egui::pos2(texto_x, rect.top() + 32.0),
        egui::Align2::LEFT_TOP,
        preset.detalhe,
        egui::FontId::proportional(12.5),
        egui::Color32::from_rgb(0xB8, 0xB8, 0xC0),
    );
    if selecionado {
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 22.0, rect.center().y),
            7.0,
            egui::Color32::from_rgb(0xFF, 0x6A, 0x00),
        );
    }
    resposta.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selecionado, preset.nome)
    });
    if craft::ui::runtime::measure::active(ui.ctx()) {
        return false;
    }
    crate::widgets::register_response(format!("export-mobile:preset-{}", preset.id), rect, &resposta);
    resposta.clicked()
}

/// O corpo do diálogo no celular: foto, tamanho, destino. Nada mais.
pub(super) fn body(app: &mut LightcraftApp, ui: &mut egui::Ui, dlg: &mut Dialog) {
    let Dialog::Export { opts, full_size, resize, photos, .. } = dlg else { return };
    let (opts_atual, cheio_atual, resize_atual, fotos_atual) =
        (opts.clone(), *full_size, *resize, photos.clone());
    let n = photos
        .as_ref()
        .map_or_else(|| app.session.selection.ids.len().max(1), |(_, ids)| ids.len());
    let atual = preset_atual(app);
    let compartilhar = app.export_mobile_compartilhar;
    let mut escolhido: Option<&'static str> = None;
    let mut destino: Option<bool> = None;

    ui.label(
        egui::RichText::new(if n == 1 {
            "Sua foto, com os ajustes aplicados".to_string()
        } else {
            format!("{n} fotos, com os ajustes aplicados")
        })
        .size(16.0)
        .strong(),
    );
    ui.label(
        egui::RichText::new("Sai sem localização (GPS) e sem número de série da câmera.")
            .size(13.0)
            .color(egui::Color32::from_rgb(0xB8, 0xB8, 0xC0)),
    );
    let compacto = ui.ctx().content_rect().height() < 500.0;
    ui.add_space(if compacto { 6.0 } else { 12.0 });
    ui.label(egui::RichText::new("Tamanho").size(13.0).strong());
    ui.add_space(4.0);
    // Paisagem/tablet: presets em 2 colunas, senão a lista rola e o
    // WhatsApp + destino nascem fora da tela (914x411).
    let duas_colunas = ui.available_width() > 560.0;
    let colunas = if duas_colunas { 2 } else { 1 };
    for linha in PRESETS.chunks(colunas) {
        ui.horizontal(|ui| {
            let largura = if duas_colunas {
                ((ui.available_width() - 8.0) / 2.0).max(1.0)
            } else {
                ui.available_width().max(1.0)
            };
            for preset in linha {
                if cartao_preset(ui, preset, preset.id == atual, largura) {
                    escolhido = Some(preset.id);
                }
            }
        });
        ui.add_space(if compacto { 6.0 } else { 8.0 });
    }
    ui.add_space(if compacto { 2.0 } else { 6.0 });
    ui.label(egui::RichText::new("Toque pra exportar a foto editada").size(13.0).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let largura = ((ui.available_width() - 8.0) / 2.0).max(1.0);
        for (rotulo, valor, id) in [
            ("Salvar na galeria", false, "export-mobile:galeria"),
            ("Compartilhar", true, "export-mobile:compartilhar"),
        ] {
            let selecionado = !valor;
            let (rect, resposta) =
                ui.allocate_exact_size(egui::vec2(largura, 52.0), egui::Sense::click());
            let fundo = if selecionado {
                egui::Color32::from_rgb(0xFF, 0x6A, 0x00)
            } else {
                egui::Color32::from_rgb(0x1D, 0x1D, 0x24)
            };
            let cor_texto = if selecionado {
                egui::Color32::from_rgb(0x14, 0x0B, 0x03)
            } else {
                egui::Color32::from_rgb(0xF2, 0xF2, 0xF5)
            };
            ui.painter().rect(
                rect,
                12.0,
                fundo,
                egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2E, 0x2E, 0x38)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                rotulo,
                egui::FontId::proportional(15.0),
                cor_texto,
            );
            resposta.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, selecionado, rotulo)
            });
            if !craft::ui::runtime::measure::active(ui.ctx()) {
                crate::widgets::register_response(id, rect, &resposta);
                if resposta.clicked() {
                    destino = Some(valor);
                }
            }
        }
    });
    if !compacto {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Salvar fica em Pictures/Lightforge, na galeria do celular.")
            .size(12.5)
                .color(egui::Color32::from_rgb(0xB8, 0xB8, 0xC0)),
        );
    }
    let _ = compartilhar;
    if let Some(id) = escolhido {
        aplicar_preset(app, dlg, id);
    }
    if let Some(valor) = destino {
        // Um toque exporta: destino e confirmação são o mesmo botão
        // grande (o rodapé do diálogo é pequeno pro dedo e duplicava
        // o destino). Erro aparece na tela; sucesso fecha o diálogo e
        // o host avisa quando a foto editada chegar na galeria/share.
        app.export_mobile_compartilhar = valor;
        match confirm(app, &opts_atual, cheio_atual, &resize_atual, fotos_atual.as_ref()) {
            Ok(_) => {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique("lightforge-export-fechar"), true);
                });
            }
            Err(e) => app.toast_error(ui.ctx(), e),
        }
    }
}

/// Confirma o exportar mobile: prepara no engine (ajustes da foto
/// selecionada/aberta entram no render) e entrega os bytes prontos ao
/// host numa thread separada — a janela nunca congela renderizando, e
/// erro de render volta pelo mesmo gancho, em pt-BR.
pub(crate) fn confirm(
    app: &mut LightcraftApp,
    opts: &ExportOptions,
    full_size: bool,
    resize: &Resize,
    photos: Option<&(u64, Vec<lightcraft_catalog::PhotoId>)>,
) -> Result<Value, String> {
    if !crate::mobile_shell::export_hook_registered() {
        return Err(
            "Exportar no celular não está ligado neste aparelho. Feche e abra o Lightforge; \
             se continuar, nada foi exportado."
                .to_string(),
        );
    }
    let ids: Vec<lightcraft_catalog::PhotoId> = match photos {
        Some((library, ids)) => {
            if *library != app.session.library_generation() {
                return Err(crate::i18n::tr(
                    "Another library was opened before the photos could be exported",
                )
                .to_string());
            }
            ids.clone()
        }
        None if !app.session.selection.ids.is_empty() => app.session.selection.ids.clone(),
        None => app.session.active().into_iter().collect(),
    };
    if ids.is_empty() {
        return Err("Escolha uma foto primeiro, depois toque em Exportar.".to_string());
    }
    // Cinto e suspensório: mesmo que o rascunho tenha vindo de um
    // preset desktop antigo, o que sai daqui é JPEG renderizado, sem
    // metadado e sem localização — nunca o arquivo original.
    let mut limpas = opts.clone();
    limpas.format = ExportFormat::Jpeg;
    limpas.metadata = MetadataPolicy::None;
    limpas.remove_location = true;
    limpas.watermark = None;
    limpas.rights = None;
    limpas.hdr = false;
    limpas.limit_kb = None;
    limpas.resize = (!full_size).then_some(*resize);
    let items = lightcraft_engine::export::prepare_batch(&mut app.session, &ids, &limpas)
        .map_err(|e| format!("Não consegui preparar a foto editada pra exportar: {e}"))?;
    let total = items.len();
    let compartilhar = app.export_mobile_compartilhar;
    std::thread::Builder::new()
        .name("lightforge-exportar".into())
        .spawn(move || {
            for item in items {
                let resultado = item
                    .run()
                    .map(|exportada| (exportada.bytes, exportada.file_name))
                    .map_err(|e| {
                        format!(
                            "Não consegui exportar a foto editada: {e}. \
                             Tente de novo; se repetir, feche outros apps pra liberar memória."
                        )
                    });
                crate::mobile_shell::deliver_exported(resultado, compartilhar);
            }
        })
        .map_err(|_| {
            "O aparelho não conseguiu iniciar a exportação (memória apertada?). \
             Feche outros apps e tente de novo."
                .to_string()
        })?;
    Ok(json!({"mobile": true, "total": total, "compartilhar": compartilhar}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_mobile_sao_jpeg_sem_gps_nem_serie() {
        for preset in &PRESETS {
            let (opts, cheio, resize) = opcoes_do_preset(preset.id);
            assert_eq!(opts.format, ExportFormat::Jpeg, "{}", preset.id);
            assert!(opts.format.is_rendered(), "{} renderiza, não copia original", preset.id);
            assert_eq!(opts.metadata, MetadataPolicy::None, "{}", preset.id);
            assert!(opts.remove_location, "{}", preset.id);
            assert!(opts.watermark.is_none(), "{}", preset.id);
            if preset.id == "original" {
                assert!(cheio);
            } else {
                assert!(!cheio, "{}", preset.id);
                let (w, h) = resize.apply(4000.0, 3000.0);
                assert!(w <= 4000 && h <= 3000, "{} nunca amplia: {w}x{h}", preset.id);
            }
        }
        let (_, _, insta) = opcoes_do_preset("instagram");
        assert_eq!(insta.apply(3000.0, 4000.0), (1013, 1350));
        let (_, _, stories) = opcoes_do_preset("stories");
        assert_eq!(stories.apply(3000.0, 4000.0), (1080, 1440));
        let (_, _, whats) = opcoes_do_preset("whatsapp");
        assert_eq!(whats.apply(4000.0, 3000.0), (1600, 1200));
    }
}
