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

/// Identidade visual: a original do LightCraft (tema/tokens), sem
/// marca paralela forçada na UI — decisão do Anthony na v12:
/// bonito + funcional primeiro, cores e estilo do original.

/// Altura do dock de ações (Importar fotos + Câmera manual) em retrato:
/// respiro de 10dp + botão de 52dp + respiro de 10dp. O dock é parte do
/// desenho — a shell reserva esta altura acima da navegação inferior e
/// a barra Java de segurança cobre exatamente o mesmo retângulo, então
/// nada flutua, duplica ou aparece fantasma através dela.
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

/// Paisagem com rail rotulado + painel lateral: celular deitado,
/// tablet deitado e janela dividida deitada (v17 — tablet/split
/// caíam no docking desktop com tira muda de ícones).
pub fn rail_nav(ctx: &egui::Context) -> bool {
    let plan = plan_for(ctx);
    plan.form_factor == FormFactor::PhoneLandscape
        || (plan.side_panel_width_dp.is_some() && plan.width_dp <= 1400.0)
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
    plan.bottom_sheet.is_some() || rail_nav(ctx)
}

/// Avaliar imagem saiu do Lightforge (Anthony, 2026-12-30: "tira qlqr
/// coisa de avaliar"): na janela de um painel só (celular), nenhuma
/// superfície mostra estrela, marca Escolher/Rejeitar, filtro por
/// avaliação/marca nem o modo Escolher fotos. O catálogo guarda os
/// campos antigos intactos — só a UI some, biblioteca antiga não
/// quebra. Desktop largo mantém o original.
pub fn ocultar_avaliacao(ctx: &egui::Context) -> bool {
    single_panel(ctx)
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

/// Gancho do host Android para entregar a foto EXPORTADA (v18): quem
/// renderiza com os ajustes é o engine (`lightcraft_engine::export`,
/// na UI), e os bytes prontos — JPEG sem GPS/série — atravessam aqui
/// para a ponte salvar na galeria (MediaStore Pictures/Lightforge) ou
/// compartilhar. Antes disto o cartão "Última foto" salvava o
/// ORIGINAL da última importada, sem ajuste nenhum, e o formulário de
/// exportar era o do desktop (pasta/caminho): os dois caminhos
/// fingiam exportar a foto editada. Erro de render também atravessa
/// (`Err` pt-BR), pra falha nunca sumir em silêncio.
/// `compartilhar`: `false` = galeria, `true` = folha de compartilhar.
static EXPORT_HOOK: std::sync::Mutex<Option<fn(Result<(Vec<u8>, String), String>, bool)>> =
    std::sync::Mutex::new(None);

pub fn set_export_hook(hook: fn(Result<(Vec<u8>, String), String>, bool)) {
    if let Ok(mut slot) = EXPORT_HOOK.lock() {
        *slot = Some(hook);
    }
}

/// Há host de exportação mobile registrado? Sem ele o exportar mobile
/// recusa (fail-closed) em vez de cair na pasta do desktop.
pub fn export_hook_registered() -> bool {
    EXPORT_HOOK.lock().map(|slot| slot.is_some()).unwrap_or(false)
}

/// Entrega o resultado do export mobile ao host. `false` = nenhum
/// host registrado (quem chamou mostra o erro; nada foi entregue).
pub fn deliver_exported(result: Result<(Vec<u8>, String), String>, compartilhar: bool) -> bool {
    let hook = EXPORT_HOOK.lock().ok().and_then(|slot| *slot);
    match hook {
        Some(hook) => {
            hook(result, compartilhar);
            true
        }
        None => false,
    }
}

/// Grupo de ajustes aberto no editor do celular (v14): UMA ferramenta por
/// vez, escolhida nos chips inferiores do painel (Luz, Cor, Efeitos…).
/// Antes todas as seções moravam numa lista rolável gigante com
/// histograma, câmera, perfil e 8 cabeçalhos antes do primeiro slider —
/// "muita coisa numa tela só, foto pequena" (A32, v13). O padrão é Luz:
/// Exposição é o primeiro slider, visível sem rolar nada.
pub fn grupo_editor(ctx: &egui::Context) -> String {
    ctx.data(|d| d.get_temp::<String>(egui::Id::unique("lightforge-grupo-editor")))
        .unwrap_or_else(|| "light".to_string())
}

pub fn set_grupo_editor(ctx: &egui::Context, grupo: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique("lightforge-grupo-editor"), grupo.to_string());
        // Trocar de grupo volta a lista pro topo: o grupo novo começa do
        // primeiro slider, não da rolagem do grupo anterior.
        d.insert_temp(egui::Id::unique("lightforge-painel-topo"), true);
    });
    ctx.request_repaint();
}

/// O painel direito deve voltar ao topo neste passe (troca de grupo).
pub fn take_painel_topo(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("lightforge-painel-topo"))).unwrap_or(false)
}

/// Rolagem vertical pedida pelo arrasto sobre um slider (v14, trava de
/// direção): dedo que desce num slider e arrasta na VERTICAL rola o
/// painel; na horizontal ajusta o valor e nunca rola. Quem aplica é o
/// painel direito, no passe seguinte, sobre o offset da rolagem dele.
pub fn pedir_rolagem_painel(ctx: &egui::Context, dy: f32) {
    if !dy.is_finite() || dy == 0.0 {
        return;
    }
    ctx.data_mut(|d| {
        let key = egui::Id::unique("lightforge-painel-rolagem-dy");
        let atual = d.get_temp::<f32>(key).unwrap_or(0.0);
        d.insert_temp(key, atual + dy);
    });
    ctx.request_repaint();
}

pub fn take_rolagem_painel(ctx: &egui::Context) -> f32 {
    ctx.data_mut(|d| d.remove_temp::<f32>(egui::Id::unique("lightforge-painel-rolagem-dy"))).unwrap_or(0.0)
}

/// Offset de rolagem do painel direito no começo do passe (o painel
/// grava; a trava de direção lê pra desfazer a rolagem exata ao trocar
/// de vertical pra horizontal, sem passar do topo).
pub fn offset_painel(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::unique("right-scroll-offset"))).unwrap_or(0.0)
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
/// - Dedo que MOVE sem o `PointerMoved` emulado (v14): o egui só sabe
///   onde o ponteiro está pelo `PointerMoved`; sem ele o press e o
///   release acontecem no mesmo lugar e nenhum arrasto (slider!) anda,
///   embora botão continue clicando. É uma diferença plausível entre
///   rotas de entrada de aparelhos/versões do Android — o lab S8 provou
///   o slider, o A32 não.
///
/// Aqui: dedo primário que desce sem press ganha press; que move sem
/// `PointerMoved` naquela posição ganha um; que sobe ou é cancelado sem
/// release ganha `PointerMoved` final + release (cancelamento também,
/// antes do `PointerGone`). Evento que já veio do egui-winit não duplica.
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
    let movidos: Vec<egui::Pos2> = raw
        .events
        .iter()
        .filter_map(|e| match e {
            egui::Event::PointerMoved(pos) => Some(*pos),
            _ => None,
        })
        .collect();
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
            egui::Event::Touch { phase: egui::TouchPhase::Move, pos, id, .. } => {
                let (pos, id) = (*pos, *id);
                eventos.push(evento);
                // Move sem PointerMoved emulado: o ponteiro do egui ficaria
                // parado no press e o arrasto não andaria (slider morto).
                if *dedo_primario == Some(id) && !movidos.contains(&pos) {
                    eventos.push(egui::Event::PointerMoved(pos));
                    injetados += 1;
                }
            }
            egui::Event::Touch { phase: egui::TouchPhase::End | egui::TouchPhase::Cancel, pos, id, .. } => {
                let (pos, id) = (*pos, *id);
                eventos.push(evento);
                if *dedo_primario == Some(id) && !tem_release {
                    // A posição final conta: sem o PointerMoved dela, um
                    // arrasto rápido em lote terminaria no último move
                    // que o egui viu, não onde o dedo soltou.
                    if !movidos.contains(&pos) {
                        eventos.push(egui::Event::PointerMoved(pos));
                        injetados += 1;
                    }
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
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 2, "cancelamento ganha posição final + release");
        assert_eq!(releases(&raw), 1);
        assert_eq!(dedo, None, "ponteiro não fica preso depois do cancelamento");
    }

    #[test]
    fn dedo_sem_botao_emulado_ganha_press_e_release() {
        let mut dedo = None;
        let mut raw = egui::RawInput { events: vec![toque(egui::TouchPhase::Start, 0)], ..Default::default() };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 2);
        let mut raw = egui::RawInput { events: vec![toque(egui::TouchPhase::End, 0)], ..Default::default() };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 2, "posição final + release");
        assert_eq!(releases(&raw), 1);
        assert_eq!(dedo, None);
    }

    #[test]
    fn dedo_que_move_sem_pointer_moved_ganha_a_posicao() {
        // v14: sem PointerMoved no Move, o ponteiro do egui fica no press
        // e nenhum arrasto anda (slider morto, botão clicando).
        let mut dedo = Some(egui::TouchId(0));
        let destino = egui::pos2(442.0, 533.0);
        let mut raw = egui::RawInput {
            events: vec![egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(0),
                phase: egui::TouchPhase::Move,
                pos: destino,
                force: None,
            }],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 1);
        assert!(raw.events.contains(&egui::Event::PointerMoved(destino)), "move ganha PointerMoved: {:?}", raw.events);
        // Com o PointerMoved do egui-winit, nada duplica.
        let mut raw = egui::RawInput {
            events: vec![
                egui::Event::Touch {
                    device_id: egui::TouchDeviceId(1),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::Move,
                    pos: destino,
                    force: None,
                },
                egui::Event::PointerMoved(destino),
            ],
            ..Default::default()
        };
        assert_eq!(super::normalizar_toque(&mut raw, &mut dedo), 0);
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
