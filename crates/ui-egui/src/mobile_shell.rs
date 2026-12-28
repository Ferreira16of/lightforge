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
/// Carvão quente das superfícies da marca (dock de ações, placa da
/// bigorna, caixa de destaque do Bem-vindo): o preto da marca com o
/// calor da forja, nunca o cinza neutro do chrome desktop.
pub const FORGE_COAL: egui::Color32 = egui::Color32::from_rgb(0x14, 0x11, 0x0D);
/// Placa elevada sobre o carvão (botão secundário, passo numerado).
pub const FORGE_PLATE: egui::Color32 = egui::Color32::from_rgb(0x24, 0x1C, 0x15);
/// Borda quente das superfícies da marca.
pub const FORGE_STROKE: egui::Color32 = egui::Color32::from_rgb(0x3A, 0x2E, 0x22);
/// Texto claro quente sobre o carvão (contraste >12:1).
pub const FORGE_INK: egui::Color32 = egui::Color32::from_rgb(0xF2, 0xEA, 0xDE);
/// Texto secundário quente sobre o carvão (contraste >7:1).
pub const FORGE_INK_DIM: egui::Color32 = egui::Color32::from_rgb(0xC4, 0xB4, 0xA2);
/// Texto sobre o laranja forja: o carvão da marca (contraste >6:1).
pub const FORGE_ON_ORANGE: egui::Color32 = egui::Color32::from_rgb(0x17, 0x13, 0x0E);

/// Altura do dock de ações (Importar fotos + Câmera manual) em retrato:
/// respiro de 10dp + botão de 52dp + respiro de 10dp. O dock é parte do
/// desenho — a shell reserva esta altura acima da navegação inferior e
/// a barra Java de segurança cobre exatamente o mesmo retângulo (mesmas
/// cores, mesmos tamanhos), então nada flutua, duplica ou aparece
/// fantasma através dela.
pub const ACTION_DOCK_H: f32 = 72.0;
/// Altura do dock em paisagem de celular: respiro de 8dp + botão de
/// 48dp + respiro de 8dp (altura é o recurso escasso deitado).
pub const ACTION_DOCK_LANDSCAPE_H: f32 = 64.0;

/// O dock de ações aparece onde o dedo é o caminho principal: retrato
/// com navegação inferior e paisagem de celular. No desktop largo quem
/// importa é a barra superior/menu originais, sem dock.
pub fn action_dock_height(ctx: &egui::Context) -> f32 {
    let plan = plan_for(ctx);
    if plan.bottom_nav_visible {
        ACTION_DOCK_H
    } else if plan.form_factor == FormFactor::PhoneLandscape {
        ACTION_DOCK_LANDSCAPE_H
    } else {
        0.0
    }
}

/// A bigorna da marca, desenhada em vetor (a mesma silhueta do ícone:
/// mesa larga de pontas afiadas, cintura côncava, base trapezoidal),
/// preenchida de laranja forja com o fio âmbar na mesa. É a assinatura
/// visual do Lightforge dentro do app — biblioteca vazia e Bem-vindo
/// abrem com ela, não com um ícone genérico de foto.
pub fn paint_anvil(painter: &egui::Painter, rect: egui::Rect) {
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    // Silhueta em pontos normalizados, no sentido horário a partir da
    // ponta esquerda da mesa. As cinturas são polilinhas curtas que
    // aproximam a curva côncava do ícone.
    let outline = [
        p(0.02, 0.30),
        p(0.98, 0.30),
        p(0.87, 0.43),
        p(0.70, 0.45),
        p(0.63, 0.53),
        p(0.62, 0.62),
        p(0.68, 0.71),
        p(0.76, 0.76),
        p(0.87, 0.88),
        p(0.13, 0.88),
        p(0.24, 0.76),
        p(0.32, 0.71),
        p(0.38, 0.62),
        p(0.37, 0.53),
        p(0.30, 0.45),
        p(0.13, 0.43),
    ];
    painter.add(egui::Shape::Path(egui::epaint::PathShape {
        points: outline.to_vec(),
        closed: true,
        fill: FORGE_ORANGE,
        stroke: egui::epaint::PathStroke::NONE,
    }));
    // O fio de luz âmbar sobre a mesa, como no ícone.
    painter.line_segment([p(0.02, 0.30), p(0.98, 0.30)], egui::Stroke::new((rect.height() * 0.045).max(1.5), FORGE_AMBER));
}

/// A placa da marca: quadrado de cantos arredondados em carvão quente
/// com a bigorna centrada — o "avatar" do Lightforge nas telas de
/// abertura. `side` é o lado da placa em dp.
pub fn paint_brand_plate(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(rect, rect.width() * 0.28, FORGE_PLATE);
    painter.rect_stroke(rect, rect.width() * 0.28, egui::Stroke::new(1.0, FORGE_STROKE), egui::StrokeKind::Inside);
    let anvil = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() * 0.72, rect.height() * 0.52));
    paint_anvil(painter, anvil);
}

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

/// Gancho do host Android para a câmera manual do dock de ações: quem
/// abre a `CameraManualActivity` é o host (ponte JNI); a shell só
/// desenha o botão no lugar dele. Desktop/headless nunca registram —
/// o botão diz, em vez de fingir, que a câmera manual é do app Android.
static CAMERA_HOOK: std::sync::Mutex<Option<fn()>> = std::sync::Mutex::new(None);

pub fn set_camera_hook(hook: fn()) {
    if let Ok(mut slot) = CAMERA_HOOK.lock() {
        *slot = Some(hook);
    }
}

/// Chama o gancho da câmera se o host registrou um.
pub fn open_camera() -> bool {
    let hook = CAMERA_HOOK.lock().ok().and_then(|slot| *slot);
    match hook {
        Some(hook) => {
            hook();
            true
        }
        None => false,
    }
}

/// Normaliza o toque Android antes do egui processar (host chama no
/// `raw_input_hook`, antes do gancho do app). O egui-winit emula o dedo
/// primário como `PointerMoved`/`PointerButton`, mas com dois buracos que
/// matam o clique no aparelho real:
///
/// - Toque CANCELADO (gesto do sistema, janela perdendo o dedo): o
///   egui-winit emite só `Touch(Cancel)` + `PointerGone`, sem soltar o
///   botão — e `PointerGone` não solta nada no egui, então o ponteiro fica
///   "pressionado" para sempre e o clique nunca completa.
/// - Dedo que desce/sobe sem o `PointerButton` emulado (outra rota de
///   entrada, filtro no caminho): sem press/release não há clique nenhum.
///
/// Aqui: dedo primário que desce sem press ganha press; que sobe ou é
/// cancelado sem release ganha release (cancelamento também, antes do
/// `PointerGone`). Press/release que já vieram do egui-winit não duplicam.
/// `dedo_primario` é o estado entre frames, guardado pelo host: o id do
/// dedo que virou o ponteiro (segundo dedo não solta o clique do
/// primeiro). Devolve quantos eventos foram injetados (o host registra
/// no log do aparelho).
pub fn normalizar_toque(raw: &mut egui::RawInput, dedo_primario: &mut Option<egui::TouchId>) -> usize {
    let tem_press = raw.events.iter().any(|e| {
        matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. })
    });
    let tem_release = raw.events.iter().any(|e| {
        matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. })
    });
    let mut injetados = 0;
    let mut eventos = Vec::with_capacity(raw.events.len() + 2);
    for evento in std::mem::take(&mut raw.events) {
        match &evento {
            egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed, .. } => {
                if !*pressed {
                    *dedo_primario = None;
                }
                eventos.push(evento);
            }
            egui::Event::Touch { phase: egui::TouchPhase::Start, pos, id, .. } => {
                let (pos, id) = (*pos, *id);
                eventos.push(evento);
                if dedo_primario.is_none() {
                    *dedo_primario = Some(id);
                }
                if *dedo_primario == Some(id) && !tem_press {
                    eventos.push(egui::Event::PointerMoved(pos));
                    eventos.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                    injetados += 2;
                }
            }
            egui::Event::Touch { phase: egui::TouchPhase::End | egui::TouchPhase::Cancel, pos, id, .. } => {
                let (pos, id) = (*pos, *id);
                eventos.push(evento);
                if *dedo_primario == Some(id) && !tem_release {
                    eventos.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                    *dedo_primario = None;
                    injetados += 1;
                }
            }
            _ => eventos.push(evento),
        }
    }
    raw.events = eventos;
    injetados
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

    fn toque(phase: egui::TouchPhase, id: u64) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(id),
            phase,
            pos: egui::pos2(352.0, 521.0), // centro do Próximo no A32 (pontos)
            force: None,
        }
    }

    fn botao(pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: egui::pos2(352.0, 521.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn releases(raw: &egui::RawInput) -> usize {
        raw.events
            .iter()
            .filter(|e| matches!(e, egui::Event::PointerButton { pressed: false, .. }))
            .count()
    }

    #[test]
    fn toque_cancelado_solta_o_botao_que_o_egui_winit_deixa_preso() {
        // Sequência real do egui-winit: Started vira press; Cancelled vira
        // só Touch(Cancel) + PointerGone, sem release.
        let mut dedo = None;
        let mut raw = egui::RawInput {
            events: vec![toque(egui::TouchPhase::Start, 0), egui::Event::PointerMoved(egui::pos2(352.0, 521.0)), botao(true)],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 0, "press do egui-winit não duplica");
        let mut raw = egui::RawInput {
            events: vec![toque(egui::TouchPhase::Cancel, 0), egui::Event::PointerGone],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 1, "cancelamento ganha o release que faltava");
        assert_eq!(releases(&raw), 1);
        assert_eq!(dedo, None, "ponteiro não fica preso depois do cancelamento");
    }

    #[test]
    fn dedo_sem_botao_emulado_ganha_press_e_release() {
        let mut dedo = None;
        let mut raw = egui::RawInput { events: vec![toque(egui::TouchPhase::Start, 0)], ..Default::default() };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 2);
        let mut raw = egui::RawInput { events: vec![toque(egui::TouchPhase::End, 0)], ..Default::default() };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 1);
        assert_eq!(releases(&raw), 1);
        assert_eq!(dedo, None);
    }

    #[test]
    fn toque_normal_do_egui_winit_nao_duplica_nem_o_segundo_dedo_solta() {
        let mut dedo = None;
        let mut raw = egui::RawInput {
            events: vec![
                toque(egui::TouchPhase::Start, 0),
                egui::Event::PointerMoved(egui::pos2(352.0, 521.0)),
                botao(true),
                toque(egui::TouchPhase::Start, 1),
                toque(egui::TouchPhase::End, 1),
            ],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 0);
        assert_eq!(releases(&raw), 0, "segundo dedo não solta o clique do primeiro");
        let mut raw = egui::RawInput {
            events: vec![toque(egui::TouchPhase::End, 0), botao(false), egui::Event::PointerGone],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 0);
        assert_eq!(dedo, None);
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
