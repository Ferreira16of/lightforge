//! Adaptador responsivo Lightforge sobre a UI ORIGINAL do LightCraft.
//!
//! Correção do Anthony (2026-12-27): nada de shell redesenhada, tela demo,
//! foto procedural ou ferramenta enfeite. Painéis, ordem, controles, nomes e
//! visual vêm do `ui-egui` original ligados no engine; este módulo só decide
//! o arranjo (pelo [`crate::mobile_layout`]), guarda a safe area e a escala
//! de fonte que o host injeta, e expõe as constantes da marca.
//!
//! Quem usa: `app::shell` (barra inferior rotulada em retrato, rail fora),
//! `docking` (painel vira folha inferior/lateral conforme a largura),
//! `panels::strip` (mesmos itens embaixo, rotulados, toque ≥48dp),
//! `panels::topbar` (busca flexível, compartilhar/exportar visíveis) e o
//! host Android (injeta `WindowInsets` + `fontScale`, abre o app original).

use crate::mobile_layout::{self, FormFactor, LayoutPlan};

/// Preto da marca Lightforge.
pub const FORGE_BLACK: egui::Color32 = egui::Color32::from_rgb(0x05, 0x05, 0x07);
/// Laranja forja (acento da marca; texto sobre ele é preto, contraste ≥4.5:1).
pub const FORGE_ORANGE: egui::Color32 = egui::Color32::from_rgb(0xFF, 0x6A, 0x00);
/// Âmbar forja (segundo tom da marca, destaques pequenos).
pub const FORGE_AMBER: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);

/// Safe area real do aparelho, em dp, injetada pelo host (WindowInsets do
/// Android: barra de status, navegação por gestos, recorte da câmera).
/// Zero = host ainda não injetou (desktop/headless); a shell encolhe a área
/// útil por estes valores antes de desenhar qualquer painel.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SafeInsets {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl SafeInsets {
    fn sane(self) -> Self {
        let fix = |v: f32| if v.is_finite() { v.clamp(0.0, 200.0) } else { 0.0 };
        Self { top: fix(self.top), bottom: fix(self.bottom), left: fix(self.left), right: fix(self.right) }
    }

    /// `rect` encolhido pelos insets (nunca inverte: mínimo 1dp por lado).
    pub fn shrink(self, rect: egui::Rect) -> egui::Rect {
        let i = self.sane();
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + i.left, rect.top() + i.top),
            egui::pos2(
                (rect.right() - i.right).max(rect.left() + i.left + 1.0),
                (rect.bottom() - i.bottom).max(rect.top() + i.top + 1.0),
            ),
        )
    }
}

fn insets_key() -> egui::Id {
    egui::Id::unique("lightforge-safe-insets")
}

fn font_scale_key() -> egui::Id {
    egui::Id::unique("lightforge-font-scale")
}

/// O host chama a cada mudança de insets (rotação, gesto, teclado).
pub fn set_safe_insets(ctx: &egui::Context, insets: SafeInsets) {
    ctx.data_mut(|d| d.insert_temp(insets_key(), insets.sane()));
}

pub fn safe_insets(ctx: &egui::Context) -> SafeInsets {
    ctx.data(|d| d.get_temp::<SafeInsets>(insets_key())).unwrap_or_default()
}

/// Escala de fonte do sistema (Android `fontScale`, 1.0 = padrão). A shell
/// aplica como zoom da UI, limitado para o layout não quebrar.
pub fn set_font_scale(ctx: &egui::Context, scale: f32) {
    let scale = if scale.is_finite() { scale.clamp(0.85, 1.6) } else { 1.0 };
    ctx.data_mut(|d| d.insert_temp(font_scale_key(), scale));
}

pub fn font_scale(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(font_scale_key())).unwrap_or(1.0)
}

/// Plano de layout da janela atual (área útil já sem a safe area).
pub fn plan_for(ctx: &egui::Context) -> LayoutPlan {
    let rect = safe_insets(ctx).shrink(ctx.content_rect());
    mobile_layout::plan(rect.width(), rect.height())
}

/// Retrato com navegação inferior rotulada (celular, janela dividida,
/// tablet retrato estreito): o rail lateral sai e os mesmos itens da
/// tira original vão para baixo, com nome e toque grande.
pub fn bottom_nav(ctx: &egui::Context) -> bool {
    plan_for(ctx).bottom_nav_visible
}

/// Caso em que um painel por vez vira folha inferior sob a foto/grade.
pub fn bottom_sheet(ctx: &egui::Context) -> bool {
    plan_for(ctx).bottom_sheet.is_some()
}

/// Paisagem de celular: foto + um painel lateral estreito, sem barra
/// inferior roubando altura; compartilhar/exportar seguem visíveis.
pub fn phone_landscape(ctx: &egui::Context) -> bool {
    plan_for(ctx).form_factor == FormFactor::PhoneLandscape
}

/// Altura da barra superior em janela de toque (celular/tablet ou janela
/// estreita): a do plano, nunca abaixo do alvo de toque de 48dp. `None` no
/// desktop largo, onde vale a altura original do tema.
pub fn top_bar_height(ctx: &egui::Context) -> Option<f32> {
    let plan = plan_for(ctx);
    (plan.width_dp <= 1400.0).then(|| plan.top_bar_height_dp.clamp(48.0, 56.0))
}

/// Janela estreita o bastante para o arranjo responsivo de um painel só
/// (folha inferior ou lateral estreita), em vez das colunas do desktop.
pub fn single_panel(ctx: &egui::Context) -> bool {
    let plan = plan_for(ctx);
    plan.bottom_sheet.is_some() || plan.form_factor == FormFactor::PhoneLandscape
}

/// Gancho do host Android para o botão Importar original: no Android não
/// há diálogo de arquivos por caminho — quem escolhe é o photo picker do
/// sistema, assíncrono, e a foto volta pela ponte copy-in até o catálogo.
/// O host registra uma vez na abertura; desktop/headless nunca registram
/// e o fluxo original de arquivos continua intacto.
static GALLERY_IMPORT_HOOK: std::sync::Mutex<Option<fn()>> = std::sync::Mutex::new(None);

pub fn set_gallery_import_hook(hook: fn()) {
    if let Ok(mut slot) = GALLERY_IMPORT_HOOK.lock() {
        *slot = Some(hook);
    }
}

/// Chama o gancho se o host registrou um. `true` = o picker abriu (o
/// comando Importar termina aqui; a foto chega depois, pela ponte).
pub fn open_gallery_import() -> bool {
    let hook = GALLERY_IMPORT_HOOK.lock().ok().and_then(|slot| *slot);
    match hook {
        Some(hook) => {
            hook();
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_insets_shrink_the_full_rect() {
        let insets = SafeInsets { top: 24.0, bottom: 16.0, left: 0.0, right: 0.0 };
        let rect = insets.shrink(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 740.0)));
        assert_eq!(rect.top(), 24.0);
        assert_eq!(rect.bottom(), 724.0);
        assert_eq!(rect.width(), 360.0);
    }

    #[test]
    fn absurd_insets_never_invert_the_rect() {
        let insets = SafeInsets { top: f32::NAN, bottom: 10_000.0, left: -5.0, right: 10_000.0 };
        let rect = insets.shrink(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 740.0)));
        assert!(rect.width() >= 1.0 && rect.height() >= 1.0);
    }

    #[test]
    fn font_scale_is_clamped() {
        let ctx = egui::Context::default();
        set_font_scale(&ctx, 3.0);
        assert_eq!(font_scale(&ctx), 1.6);
        set_font_scale(&ctx, f32::NAN);
        assert_eq!(font_scale(&ctx), 1.0);
    }
}
