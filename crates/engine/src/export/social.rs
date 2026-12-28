//! Social / sharing / print export presets (Lightforge, rodada 2 frente 6).
//!
//! These are ordinary [`ExportPreset`] params — the same `app.export` JSON the
//! dialog, the CLI and automation already speak — plus the guidance a preset
//! alone cannot express: the crop aspect the destination expects and, for
//! Stories, the area its own interface covers. A preset never crops: the
//! export options have no crop-to-aspect setting, so `crop_aspect` is for the
//! UI to offer (or apply, with the user's confirmation) before exporting, and
//! the resize only guarantees the output fits the destination's box without
//! ever enlarging the photo.
//!
//! Every preset here is safe to share by construction: `metadata: copyright`
//! embeds creator/copyright only (no GPS, no camera serial, no lens, no
//! people names, no capture settings) and `removeLocation: true` is set as
//! well, so even a later edit of the metadata policy cannot leak location
//! without also flipping an explicit second switch. Colour is sRGB, which is
//! what every destination below assumes; a wider space would be re-encoded
//! (and usually mangled) by the receiving app anyway.

use super::options::ExportPreset;
use super::{ExportOptions, MetadataPolicy};

/// Fractions of the frame a destination's own interface covers (0..1 per
/// edge). Guidance for composing/cropping, not a guarantee: the apps move
/// their overlays between versions, so treat these as "keep faces and text
/// out of here", with margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeArea {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// One sharing destination: its export params plus crop/safe-area guidance.
#[derive(Clone, Debug, PartialEq)]
pub struct SocialPreset {
    /// Stable machine id (never shown; safe to persist in prefs/queues).
    pub id: &'static str,
    /// Built-in preset name (the i18n key, as with the other built-ins).
    pub name: &'static str,
    /// `app.export` params, exactly as stored in an [`ExportPreset`].
    pub params: serde_json::Value,
    /// The destination's pixel box the output must fit inside, when it has
    /// one (`None`: full size, e.g. sending as a document).
    pub target_px: Option<(u32, u32)>,
    /// Crop aspect (width, height) the destination displays without its own
    /// crop, when there is one. Guidance only — see the module docs.
    pub crop_aspect: Option<(u32, u32)>,
    /// Area the destination's interface covers, when that matters.
    pub safe_area: Option<SafeArea>,
    /// One line for the user, pt-BR (the Lightforge default language).
    pub note_pt_br: &'static str,
}

impl SocialPreset {
    /// The preset as a built-in export preset (what the dialog lists).
    pub fn as_export_preset(&self) -> ExportPreset {
        ExportPreset { name: self.name.into(), params: self.params.clone() }
    }

    /// The export options these params produce.
    pub fn options(&self) -> ExportOptions {
        ExportOptions::from_json(&self.params)
    }

    /// Whether these options are safe to share: no location can be embedded
    /// and at most creator/copyright metadata rides along.
    pub fn is_share_safe(&self) -> bool {
        let o = self.options();
        o.remove_location && matches!(o.metadata, MetadataPolicy::Copyright | MetadataPolicy::None)
    }

    /// Output size for a `w × h` (cropped, full-resolution) photo.
    pub fn output_size(&self, w: u32, h: u32) -> (usize, usize) {
        match self.options().resize {
            Some(r) => r.apply(f64::from(w.max(1)), f64::from(h.max(1))),
            None => (w.max(1) as usize, h.max(1) as usize),
        }
    }

    /// These params with a text watermark burned in (the user's handle, from
    /// their profile — never invented here). Empty/blank text returns the
    /// params unchanged, so "no watermark configured" is not an error.
    /// The mark sits bottom-right, small, with a shadow for legibility;
    /// for Stories the bottom inset clears the reply bar area.
    pub fn params_with_watermark(&self, text: &str) -> serde_json::Value {
        let text = text.trim();
        if text.is_empty() {
            return self.params.clone();
        }
        let mut params = self.params.clone();
        let inset_y = if self.safe_area.is_some() { 0.22 } else { 0.03 };
        if let Some(obj) = params.as_object_mut() {
            obj.insert(
                "watermark".into(),
                serde_json::json!({
                    "text": text,
                    "size": 0.032,
                    "opacity": 0.85,
                    "anchor": "bottomRight",
                    "insetX": 0.03,
                    "insetY": inset_y,
                    "shadow": true,
                }),
            );
        }
        params
    }
}

fn preset(
    id: &'static str,
    name: &'static str,
    params: serde_json::Value,
    geometry: (Option<(u32, u32)>, Option<(u32, u32)>, Option<SafeArea>),
    note_pt_br: &'static str,
) -> SocialPreset {
    let (target_px, crop_aspect, safe_area) = geometry;
    SocialPreset { id, name, params, target_px, crop_aspect, safe_area, note_pt_br }
}

/// The sharing destinations, in the order a phone UI should offer them.
/// Sizes are the destinations' published display sizes as of 2026; every
/// app re-encodes, so quality is chosen to survive that re-encode without
/// sending a file many times larger than what will be displayed.
pub fn social_presets() -> Vec<SocialPreset> {
    // Shared by every preset below: sRGB, creator/copyright only, no location.
    let safe = |extra: serde_json::Value| {
        let mut base = serde_json::json!({
            "format": "jpeg",
            "colorSpace": "srgb",
            "metadata": "copyright",
            "removeLocation": true,
            "dontEnlarge": true,
        });
        if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                base.insert(k.clone(), v.clone());
            }
        }
        base
    };
    vec![
        preset(
            "instagram-feed-4x5",
            "Instagram Feed",
            safe(serde_json::json!({"quality": 90, "width": 1080, "height": 1350, "fit": "widthHeight", "sharpen": "screen", "ppi": 72})),
            (Some((1080, 1350)), Some((4, 5)), None),
            "Feed em 4:5 (1080 × 1350), o maior formato do feed. Sem GPS nem dados da câmera.",
        ),
        preset(
            "instagram-feed-square",
            "Instagram Feed (Square)",
            safe(serde_json::json!({"quality": 90, "width": 1080, "height": 1080, "fit": "widthHeight", "sharpen": "screen", "ppi": 72})),
            (Some((1080, 1080)), Some((1, 1)), None),
            "Feed quadrado (1080 × 1080). Sem GPS nem dados da câmera.",
        ),
        preset(
            "instagram-story",
            "Instagram Story / Reel",
            safe(serde_json::json!({"quality": 90, "width": 1080, "height": 1920, "fit": "widthHeight", "sharpen": "screen", "ppi": 72})),
            // safe area: profile row / close button on top, reply bar + stickers below
            (Some((1080, 1920)), Some((9, 16)), Some(SafeArea { top: 0.14, right: 0.06, bottom: 0.20, left: 0.06 })),
            "Story/Reel em 9:16 (1080 × 1920). Rosto e texto fora das faixas de cima e de baixo, onde fica a interface do app.",
        ),
        preset(
            "whatsapp-photo",
            "WhatsApp Photo",
            safe(serde_json::json!({"quality": 85, "longEdge": 1600, "sharpen": "screen", "ppi": 72})),
            (Some((1600, 1600)), None, None),
            "Foto pra conversa: 1600 px no lado maior, perto do que o WhatsApp mantém — ele recomprime de qualquer jeito. Sem GPS.",
        ),
        preset(
            "whatsapp-document",
            "WhatsApp Document (full quality)",
            safe(serde_json::json!({"quality": 95, "longEdge": 0, "ppi": 240})),
            (None, None, None),
            "Pra mandar como documento, sem a compressão da conversa: tamanho total, qualidade 95. Ainda sem GPS.",
        ),
        preset(
            "print-10x15",
            "Print 4 × 6 in (10 × 15 cm)",
            // `fit` defaults to dimensions: 1800 × 1200 either way round, so a
            // portrait photo prints portrait without a second preset.
            safe(serde_json::json!({"quality": 95, "width": 1800, "height": 1200, "sharpen": "matte", "ppi": 300})),
            (Some((1800, 1200)), Some((3, 2)), None),
            "Revelação 10 × 15 cm a 300 ppi (1800 × 1200), sRGB — o que laboratório comum espera. Sem GPS.",
        ),
        preset(
            "print-a4",
            "Print A4 (300 ppi)",
            safe(serde_json::json!({"quality": 95, "width": 2480, "height": 3508, "sharpen": "matte", "ppi": 300})),
            (Some((2480, 3508)), Some((210, 297)), None),
            "A4 a 300 ppi (2480 × 3508), sRGB. Pra gráfica com perfil próprio, use o módulo de impressão/fotolivro. Sem GPS.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_social_preset_is_valid_and_share_safe() {
        let mut ids: Vec<&str> = Vec::new();
        for p in social_presets() {
            ExportOptions::from_params(&p.params).unwrap_or_else(|e| panic!("{}: {e}", p.id));
            assert!(p.is_share_safe(), "{} must not embed location or camera data", p.id);
            let o = p.options();
            assert_eq!(o.metadata, MetadataPolicy::Copyright, "{}", p.id);
            assert!(o.remove_location, "{}", p.id);
            assert!(!ids.contains(&p.id), "duplicate id {}", p.id);
            ids.push(p.id);
        }
    }

    #[test]
    fn outputs_fit_the_destination_box_and_never_enlarge() {
        for p in social_presets() {
            for (w, h) in [(6000, 4000), (4000, 6000), (3000, 3000), (800, 600), (12000, 3000)] {
                let (ow, oh) = p.output_size(w, h);
                assert!(ow <= w as usize && oh <= h as usize, "{} enlarged {w}×{h} to {ow}×{oh}", p.id);
                if let Some((tw, th)) = p.target_px {
                    // print presets fit either orientation; the rest bind each edge
                    let fits = (ow <= tw as usize && oh <= th as usize) || (ow <= th as usize && oh <= tw as usize);
                    assert!(fits, "{} output {ow}×{oh} escapes {tw}×{th} for {w}×{h}", p.id);
                }
            }
        }
        // a 4:5-cropped photo lands exactly on the feed size; a 3:2 photo is
        // not cropped by the preset, it just fits the box
        let feed = &social_presets()[0];
        assert_eq!(feed.output_size(4000, 5000), (1080, 1350));
        assert_eq!(feed.output_size(6000, 4000), (1080, 720));
        let story = social_presets().into_iter().find(|p| p.id == "instagram-story").unwrap();
        assert_eq!(story.output_size(2250, 4000), (1080, 1920));
        assert!(story.safe_area.is_some_and(|s| s.top > 0.0 && s.bottom > s.top));
    }

    #[test]
    fn watermark_is_opt_in_and_valid() {
        for p in social_presets() {
            assert_eq!(p.params_with_watermark("  "), p.params, "{}: blank handle means no watermark", p.id);
            let marked = p.params_with_watermark("@fotografa");
            let o = ExportOptions::from_params(&marked).unwrap_or_else(|e| panic!("{}: {e}", p.id));
            assert_eq!(o.watermark.map(|w| w.text).as_deref(), Some("@fotografa"), "{}", p.id);
            // burning a watermark never weakens the metadata policy
            assert!(o.remove_location && o.metadata == MetadataPolicy::Copyright, "{}", p.id);
        }
    }
}
