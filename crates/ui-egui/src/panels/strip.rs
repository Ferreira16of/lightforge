//! The vertical tool strip at the far right (Presets, Edit, Crop, Remove, Masking, Red Eye …).

use egui::vec2;
use serde_json::json;

use crate::LightcraftApp;
use crate::docking::Panel;
use crate::icons::Icon;
use crate::state::RightPanel;
use crate::theme::Tokens;
use crate::widgets::icon_button;

/// Height of one tool button.
const BUTTON_H: f32 = 40.0;
/// Altura do botão em janela de toque (Lightforge: celular/tablet, ou
/// janela estreita): alvo de toque de pelo menos 48dp, sem hover.
const TOUCH_BUTTON_H: f32 = 48.0;

/// Altura do botão da tira nesta janela: 48dp onde o dedo é o caminho
/// principal (largura útil de tablet para baixo), 40dp no desktop largo.
fn button_h(ctx: &egui::Context) -> f32 {
    if crate::mobile_shell::plan_for(ctx).width_dp <= 1400.0 { TOUCH_BUTTON_H } else { BUTTON_H }
}
/// Space between tool buttons.
const GAP: f32 = 6.0;

/// Keep one definition of the actual Panel frame for drawing and its intrinsic reservation.
fn panel_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(t.chrome)
        .inner_margin(egui::Margin::symmetric(0, craft::theme::Space::S8.px() as i8))
        .stroke(egui::Stroke::new(1.0, t.divider))
}

/// Panel's documented separator is outside the frame, in its inner-facing outer margin.
/// Resolve that public style metric without drawing controls or creating an egui hit owner.
fn frame_with_separator(mut frame: egui::Frame, style: &egui::Style) -> egui::Frame {
    let separator = style.visuals.widgets.noninteractive.bg_stroke.width.round() as i8;
    frame.outer_margin.left = frame.outer_margin.left.saturating_add(separator);
    frame
}

fn centered_reservation(outer_width: f32, child_width: f32, frame: egui::Frame) -> f32 {
    let content_width = (outer_width - frame.total_margin().sum().x).max(0.0);
    let centered_overflow = (child_width - content_width).max(0.0) / 2.0;
    (outer_width - centered_overflow).max(0.0)
}

/// The room the existing fixed-width, centered-content Panel actually leaves unavailable to
/// its neighbor. Its frame response can extend past the host; shell reservation must not
/// confuse this consumed extent with the Panel's requested presentation width.
pub(crate) fn shell_extent(ctx: &egui::Context) -> f32 {
    // Paisagem de celular reserva o rail rotulado inteiro.
    if crate::mobile_shell::rail_nav(ctx) {
        return LANDSCAPE_RAIL_W;
    }
    let t = Tokens::get(ctx);
    let frame = frame_with_separator(panel_frame(&t), &ctx.global_style());
    centered_reservation(t.strip_w, t.strip_w, frame)
}

fn presentation_rect(mut slot: egui::Rect, width: f32, rtl: bool) -> egui::Rect {
    if rtl {
        slot.max.x = slot.min.x + width;
    } else {
        slot.min.x = slot.max.x - width;
    }
    slot
}

/// Draw exactly once in the original presentation footprint, independently of the consumed
/// extent. Merely narrowing the parent would narrow the content again and move every button.
/// The outside edge stays fixed in both directions; only the inside clip grows to the same
/// footprint the old declared-width slot supplied. The viewport still bounds every hit/paint.
pub(crate) fn show_in_shell(app: &mut LightcraftApp, ui: &mut egui::Ui, rtl: bool) {
    // Retrato: a tira vira a barra inferior rotulada (`show_bottom`,
    // desenhada pela shell); o rail lateral não desenha.
    if crate::mobile_shell::bottom_nav(ui.ctx()) {
        return;
    }
    // Paisagem de celular: rail rotulado com os mesmos seis destinos
    // da barra inferior — nunca a tira muda de ícones do desktop.
    if crate::mobile_shell::rail_nav(ui.ctx()) {
        let rect = presentation_rect(ui.max_rect(), LANDSCAPE_RAIL_W, rtl);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("lightforge-landscape-rail").max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.ctx().content_rect()));
        show_landscape_rail(app, &mut child);
        return;
    }
    let width = Tokens::get(ui.ctx()).strip_w;
    let rect = presentation_rect(ui.max_rect(), width, rtl);
    let mut clip = ui.clip_rect();
    if rtl {
        clip.max.x = clip.max.x.max(rect.max.x);
    } else {
        clip.min.x = clip.min.x.min(rect.min.x);
    }
    let clip = clip.intersect(rect).intersect(ui.ctx().content_rect());
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("legacy-tool-strip-frame").max_rect(rect));
    child.set_clip_rect(clip);
    show(app, &mut child);
}

/// Um destino da navegação mobile: os mesmos painéis da tira original,
/// com nome curto que cabe inteiro no item (nada de reticências).
struct Destination {
    id: &'static str,
    icon: Icon,
    /// Rótulo pintado (curto: "Estilos" em vez de "Predefinições").
    label: &'static str,
    /// Nome inteiro do painel, para acessibilidade e para a folha Mais.
    full_label: &'static str,
    panel: Option<Panel>,
    right: Option<RightPanel>,
    command: &'static str,
}

/// Os seis destinos fixos da navegação mobile (retrato embaixo,
/// paisagem no rail rotulado): cabem inteiros em 360dp, sem rolar,
/// sem item fatiado na borda e sem depender de hover. O resto das
/// ferramentas mora na folha "Mais", em linhas grandes e nomeadas —
/// a barra rolável de 12 itens da v11 escondia metade do app atrás
/// de um gesto que ninguém descobria.
const DESTINATIONS: [Destination; 6] = [
    Destination { id: "library", icon: Icon::Photos, label: "Library", full_label: "Library", panel: Some(Panel::Library), right: None, command: "view.leftPanel" },
    Destination { id: "presets", icon: Icon::Presets, label: "Styles", full_label: "Presets", panel: Some(Panel::Presets), right: None, command: "panel.presets" },
    Destination { id: "edit", icon: Icon::Sliders, label: "Edit", full_label: "Edit", panel: Some(Panel::Tools), right: Some(RightPanel::Edit), command: "panel.edit" },
    Destination { id: "crop", icon: Icon::Crop, label: "Crop", full_label: "Crop", panel: Some(Panel::Tools), right: Some(RightPanel::Crop), command: "panel.crop" },
    Destination { id: "masking", icon: Icon::Mask, label: "Masking", full_label: "Masking", panel: Some(Panel::Tools), right: Some(RightPanel::Masking), command: "panel.masking" },
    Destination { id: "more", icon: Icon::More, label: "More", full_label: "More tools", panel: None, right: None, command: "" },
];

/// As ferramentas da folha Mais, na ordem da tira original.
const MORE_TOOLS: [Destination; 6] = [
    Destination { id: "remove", icon: Icon::Eraser, label: "Remove", full_label: "Remove", panel: Some(Panel::Tools), right: Some(RightPanel::Remove), command: "panel.remove" },
    Destination { id: "redeye", icon: Icon::RedEye, label: "Red Eye", full_label: "Red Eye", panel: Some(Panel::Tools), right: Some(RightPanel::RedEye), command: "panel.redeye" },
    Destination { id: "versions", icon: Icon::Versions, label: "Versions", full_label: "Versions", panel: Some(Panel::Tools), right: Some(RightPanel::Versions), command: "panel.versions" },
    Destination { id: "activity", icon: Icon::Activity, label: "History", full_label: "History", panel: Some(Panel::Tools), right: Some(RightPanel::Activity), command: "panel.activity" },
    Destination { id: "keywords", icon: Icon::Tag, label: "Keywords", full_label: "Keywords", panel: Some(Panel::Tools), right: Some(RightPanel::Keywords), command: "panel.keywords" },
    Destination { id: "info", icon: Icon::Info, label: "Info", full_label: "Info", panel: Some(Panel::Tools), right: Some(RightPanel::Info), command: "panel.info" },
];

fn more_open_key() -> egui::Id {
    egui::Id::unique("lightforge-more-open")
}

/// A folha Mais está aberta (o voltar fecha ela antes de qualquer
/// outra coisa — ver `view.back`).
pub(crate) fn more_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(more_open_key())).unwrap_or(false)
}

pub(crate) fn set_more_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(more_open_key(), open));
    ctx.request_repaint();
}

/// O destino está selecionado: painel da folha + ferramenta atual.
/// "Mais" acende quando a ferramenta atual mora dentro dele, para a
/// navegação nunca fingir que nada está aberto.
fn destination_selected(app: &LightcraftApp, ctx: &egui::Context, dest: &Destination) -> bool {
    let active_panel = crate::docking::mobile_panel(app, ctx);
    match dest.id {
        "more" => {
            active_panel == Some(Panel::Tools)
                && MORE_TOOLS.iter().any(|tool| tool.right == Some(app.ui.right))
        }
        _ => match (dest.panel, dest.right) {
            (Some(Panel::Tools), Some(right)) => active_panel == Some(Panel::Tools) && app.ui.right == right,
            (Some(panel), _) => active_panel == Some(panel),
            _ => false,
        },
    }
}

/// Sem foto, só Biblioteca, Histórico e Mais respondem; o resto espera
/// legível (não apagado) até a primeira foto — tocar num destino de
/// edição sem foto diz o que falta em vez de abrir folha vazia.
fn destination_enabled(app: &LightcraftApp, dest: &Destination) -> bool {
    app.session.active().is_some() || matches!(dest.id, "library" | "activity" | "more")
}

/// Vai ao destino: mesma semântica da tira original (comandos
/// `panel.*`), com a folha mobile apontada para o painel certo.
/// Biblioteca volta à grade; ferramenta de edição abre a foto em
/// detalhe se ainda estiver na grade (editar olhando a grade era um
/// dos becos da navegação antiga).
fn activate_destination(app: &mut LightcraftApp, ui: &egui::Ui, dest: &Destination) {
    if dest.id == "more" {
        set_more_open(ui.ctx(), !more_open(ui.ctx()));
        return;
    }
    set_more_open(ui.ctx(), false);
    crate::docking::set_mobile_panel(ui.ctx(), dest.panel);
    let already = match (dest.id, dest.right) {
        ("library", _) => app.ui.left_panel,
        ("presets", _) => app.ui.presets,
        (_, Some(right)) => app.ui.right == right,
        _ => false,
    };
    if dest.id == "library" && !app.ui.view.is_grid() {
        let _ = app.run("view.photoGrid", json!({}));
    }
    if dest.right.is_some() && app.ui.view.is_grid() && app.session.active().is_some() {
        let _ = app.run("view.detail", json!({}));
    }
    if !already && !dest.command.is_empty() {
        run_panel(app, ui, dest.command);
    }
    ui.ctx().request_repaint();
}

/// Um item da navegação: ícone + rótulo inteiro, alvo cheio do
/// retângulo, selecionado com placa do tema original + acento +
/// semibold (o sinal nunca é só a cor).
fn nav_item(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, dest: &Destination, rect: egui::Rect, registry_prefix: &str) {
    let selected = destination_selected(app, ui.ctx(), dest);
    let enabled = destination_enabled(app, dest);
    let response = ui.interact(rect, egui::Id::unique((registry_prefix, dest.id)), egui::Sense::click());
    crate::widgets::register_response(format!("{registry_prefix}:{}", dest.id), rect, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, enabled, selected, crate::i18n::tr(dest.full_label))
    });
    let ink = if !enabled {
        t.text_disabled
    } else if selected {
        t.accent
    } else {
        t.icon
    };
    if selected {
        let plate = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + rect.height() * 0.34),
            vec2(52.0_f32.min(rect.width() - 8.0), 30.0),
        );
        ui.painter().rect_filled(plate, 15.0, t.tool_active);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect.shrink(2.0), 10.0, egui::Stroke::new(2.0, t.focus), egui::StrokeKind::Inside);
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + rect.height() * 0.34),
        vec2(23.0, 23.0),
    );
    crate::icons::paint(ui.painter(), icon_rect, dest.icon, ink);
    let label = crate::i18n::tr(dest.label);
    let face = if selected { t.semibold(11.5) } else { egui::FontId::proportional(11.5) };
    let galley = ui.painter().layout_no_wrap(label.to_string(), face, ink);
    let label_pos = egui::pos2(rect.center().x, rect.bottom() - 11.0) - galley.size() / 2.0;
    ui.painter().galley(label_pos, galley, ink);
    if response.clicked() {
        if enabled {
            activate_destination(app, ui, dest);
        } else {
            app.toast(ui.ctx(), crate::i18n::tr("No photo yet — import one to edit"));
        }
    }
}

/// Barra inferior do retrato: seis destinos fixos dividindo a largura
/// exata, nas cores do tema original. Nada rola, nada corta, nada
/// duplica o dock de ações logo acima.
pub(crate) fn show_bottom(app: &mut LightcraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let plan = crate::mobile_shell::plan_for(ui.ctx());
    let height = plan.bottom_nav_height_dp.max(56.0);
    let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), height));
    ui.painter().rect_filled(rect, 0.0, t.chrome);
    ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, t.divider));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("lightforge-bottom-nav").max_rect(rect));
    crate::widgets::announce_region(&child, egui::accesskit::Role::Toolbar, crate::i18n::tr("Tool strip"));
    let item_w = rect.width() / DESTINATIONS.len() as f32;
    for (i, dest) in DESTINATIONS.iter().enumerate() {
        let item_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + item_w * i as f32, rect.top()),
            vec2(item_w, height),
        );
        nav_item(app, &mut child, &t, dest, item_rect, "bottomnav");
    }
}

/// Largura do rail rotulado da paisagem de celular.
pub(crate) const LANDSCAPE_RAIL_W: f32 = 76.0;

/// Rail da paisagem de celular: os mesmos seis destinos, rotulados,
/// na vertical — a tira de ícones mudos do desktop (sem Biblioteca,
/// sem nome, selecionado em azul solto) não servia de navegação.
pub(crate) fn show_landscape_rail(app: &mut LightcraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    // v17: rail dentro da safe area (paisagem pequena cortava o Mais)
    let rect = ui.max_rect().intersect(ui.ctx().content_rect());
    ui.painter().rect_filled(rect, 0.0, t.chrome);
    ui.painter().vline(rect.left(), rect.y_range(), egui::Stroke::new(1.0, t.divider));
    crate::widgets::announce_region(ui, egui::accesskit::Role::Toolbar, crate::i18n::tr("Tool strip"));
    let item_h = (rect.height() / DESTINATIONS.len() as f32).clamp(48.0, 68.0);
    let top = rect.top() + ((rect.height() - item_h * DESTINATIONS.len() as f32) / 2.0).max(0.0);
    for (i, dest) in DESTINATIONS.iter().enumerate() {
        let item_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), top + item_h * i as f32),
            vec2(rect.width(), item_h),
        );
        nav_item(app, ui, &t, dest, item_rect, "railnav");
    }
}

/// Folha "Mais ferramentas": véu + folha inferior com as ferramentas
/// que não cabem na navegação, em linhas de 56dp nomeadas, mais
/// Exportar, Configurações e Sobre. Tocar fora ou no voltar fecha.
pub(crate) fn show_more_sheet(app: &mut LightcraftApp, ui: &mut egui::Ui, safe: egui::Rect, bottom_reserve: f32) {
    if !more_open(ui.ctx()) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    // Véu sobre tudo menos a navegação (que continua tocável para
    // fechar/trocar de destino sem beco).
    let veil = egui::Rect::from_min_max(safe.min, egui::pos2(safe.right(), safe.bottom() - bottom_reserve));
    let veil_resp = ui.interact(veil, egui::Id::unique("lightforge-more-veil"), egui::Sense::click());
    ui.painter().rect_filled(veil, 0.0, egui::Color32::from_black_alpha(140));
    if veil_resp.clicked() {
        set_more_open(ui.ctx(), false);
        return;
    }
    // v17: paisagem/tela curta usa 2 colunas — 9 linhas de 56dp
    // estouravam a folha e Exportar/Configurações sumiam.
    let cols = if veil.width() > veil.height() { 2.0 } else { 1.0 };
    let row_h = 52.0;
    let rows = ((MORE_TOOLS.len() as f32 + 3.0) / cols).ceil();
    let sheet_h = (52.0 + rows * row_h + 12.0).min(veil.height() - 24.0);
    let sheet = egui::Rect::from_min_max(
        egui::pos2(safe.left(), veil.bottom() - sheet_h),
        egui::pos2(safe.right(), veil.bottom()),
    );
    ui.painter().rect_filled(sheet, egui::CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 }, t.chrome);
    ui.painter().rect_stroke(sheet, egui::CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 }, egui::Stroke::new(1.0, t.divider), egui::StrokeKind::Inside);
    // Alça + título + fechar.
    let pill = egui::Rect::from_center_size(egui::pos2(sheet.center().x, sheet.top() + 12.0), vec2(44.0, 5.0));
    ui.painter().rect_filled(pill, 2.5, t.divider);
    ui.painter().text(
        egui::pos2(sheet.left() + 20.0, sheet.top() + 38.0),
        egui::Align2::LEFT_CENTER,
        crate::i18n::tr("More tools"),
        t.semibold(17.0),
        t.text,
    );
    let close_rect = egui::Rect::from_center_size(egui::pos2(sheet.right() - 28.0, sheet.top() + 38.0), vec2(48.0, 48.0));
    let close = ui.interact(close_rect, egui::Id::unique("lightforge-more-close"), egui::Sense::click());
    crate::widgets::register_response("more:close", close_rect, &close);
    close.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, crate::i18n::tr("Close")));
    crate::icons::paint(ui.painter(), egui::Rect::from_center_size(close_rect.center(), vec2(20.0, 20.0)), Icon::Close, t.icon);
    if close.clicked() {
        set_more_open(ui.ctx(), false);
        return;
    }
    let has_photo = app.session.active().is_some();
    let mut idx = 0.0f32;
    let pos = |idx: f32| {
        let col_w = (sheet.width() - 16.0) / cols;
        egui::Rect::from_min_size(
            egui::pos2(sheet.left() + 8.0 + (idx % cols) * col_w, sheet.top() + 52.0 + (idx / cols).floor() * row_h),
            vec2(col_w - 4.0, row_h),
        )
    };
    for dest in MORE_TOOLS.iter() {
        let row = pos(idx);
        idx += 1.0;
        if more_row(app, ui, &t, dest.icon, crate::i18n::tr(dest.full_label), destination_selected(app, ui.ctx(), dest), destination_enabled(app, dest), row, &format!("more:{}", dest.id)) {
            activate_destination(app, ui, dest);
            return;
        }
    }
    // Exportar / Configurações / Sobre: ações, não painéis.
    let actions: [(&str, Icon, &str, &str, bool); 3] = [
        ("export", Icon::Share, "Export photo", "dialog.export", has_photo),
        ("settings", Icon::Gear, "Settings", "app.settings", true),
        ("about", Icon::Info, "About", "app.about", true),
    ];
    for (id, icon, label, command, enabled) in actions {
        let row = pos(idx);
        idx += 1.0;
        if more_row(app, ui, &t, icon, crate::i18n::tr(label), false, enabled, row, &format!("more:{id}")) {
            set_more_open(ui.ctx(), false);
            if let Err(e) = app.run(command, json!({})) {
                app.toast_error(ui.ctx(), e);
            }
            return;
        }
    }
}

/// Uma linha da folha Mais: ícone, nome inteiro, chevron; selecionada
/// com placa do tema. Devolve se foi tocada (e estava habilitada).
#[allow(clippy::too_many_arguments)]
fn more_row(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, icon: Icon, label: &str, selected: bool, enabled: bool, rect: egui::Rect, registry: &str) -> bool {
    let response = ui.interact(rect, egui::Id::unique(registry), egui::Sense::click());
    crate::widgets::register_response(registry, rect, &response);
    response.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::Button, enabled, selected, label));
    if selected {
        ui.painter().rect_filled(rect, 14.0, t.tool_active);
    } else if response.is_pointer_button_down_on() && enabled {
        ui.painter().rect_filled(rect, 14.0, t.pressed);
    }
    let ink = if !enabled { t.text_disabled } else if selected { t.accent } else { t.icon };
    let text_ink = if !enabled { t.text_disabled } else { t.text };
    crate::icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(egui::pos2(rect.left() + 28.0, rect.center().y), vec2(24.0, 24.0)),
        icon,
        ink,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 56.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if selected { t.semibold(16.0) } else { egui::FontId::proportional(16.0) },
        text_ink,
    );
    crate::icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(egui::pos2(rect.right() - 24.0, rect.center().y), vec2(16.0, 16.0)),
        Icon::ChevronRight,
        t.text_dim,
    );
    if response.clicked() && !enabled {
        app.toast(ui.ctx(), crate::i18n::tr("No photo yet — import one to edit"));
        return false;
    }
    response.clicked() && enabled
}


/// O dock de ações: "Importar fotos" (primário, acento original) e
/// "Câmera manual" (secundário, botão do tema), encaixado de
/// borda a borda logo acima da navegação inferior — parte do desenho,
/// com a altura reservada pela shell (`mobile_shell::action_dock_height`),
/// nunca um remendo flutuante sobre o conteúdo. É a ÚNICA fileira
/// Importar/Câmera: a reserva Java do Android só aparece se o egui
/// nunca desenhar — sobrepor as duas desalinhava no S8 (v10).
/// Importar roda o comando original (`file.addPhotos`, que no Android
/// abre o photo picker pelo gancho do host); Câmera chama o gancho do
/// host e, sem host (janela estreita no desktop), diz onde ela mora.
pub(crate) fn show_action_dock(app: &mut LightcraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, t.chrome);
    ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, t.divider));
    crate::widgets::announce_region(ui, egui::accesskit::Role::Toolbar, crate::i18n::tr("Import and camera"));
    // Margens e respiros do sistema: 16dp nas bordas, 12dp entre os
    // botões; o primário leva um pouco mais de largura que o secundário.
    let pad = 16.0;
    let gap = 12.0;
    let inner = rect.shrink2(vec2(pad, (rect.height() - 52.0).max(16.0) / 2.0));
    let total = inner.width() - gap;
    let import_w = (total * 0.54).round();
    let import_rect = egui::Rect::from_min_size(inner.min, vec2(import_w, inner.height()));
    let camera_rect = egui::Rect::from_min_size(egui::pos2(inner.left() + import_w + gap, inner.top()), vec2(total - import_w, inner.height()));
    if dock_button(ui, &t, import_rect, "dock:import", crate::i18n::tr("Import Photos"), true) {
        if let Err(e) = app.run("file.addPhotos", json!({})) {
            app.toast_error(ui.ctx(), e);
        }
    }
    if dock_button(ui, &t, camera_rect, "dock:camera", crate::i18n::tr("Manual Camera"), false) && !crate::mobile_shell::open_camera() {
        app.toast(ui.ctx(), crate::i18n::tr("The manual camera lives in the Lightforge Android app"));
    }
}

/// Um botão do dock: alvo cheio do retângulo (≥48dp), glifo + rótulo
/// semibold centrados, estados de toque e foco do tema original.
fn dock_button(ui: &mut egui::Ui, t: &Tokens, rect: egui::Rect, id: &str, label: &str, primary: bool) -> bool {
    let response = ui.interact(rect, egui::Id::unique(id), egui::Sense::click());
    crate::widgets::register_response(id, rect, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
    let pressed = response.is_pointer_button_down_on();
    // Primário no acento original do LightCraft; secundário no botão
    // do tema. Nada de cor de marca forçada na UI (Anthony, v12).
    let (fill, ink) = if primary {
        (if pressed { t.accent.gamma_multiply(0.85) } else { t.accent }, t.on_accent)
    } else if pressed {
        (t.pressed, t.text)
    } else {
        (t.button, t.text)
    };
    ui.painter().rect_filled(rect, 14.0, fill);
    if !primary {
        ui.painter().rect_stroke(rect, 14.0, egui::Stroke::new(1.0, t.button_border), egui::StrokeKind::Inside);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 16.0, egui::Stroke::new(2.0, t.focus), egui::StrokeKind::Outside);
    }
    // Glifo à esquerda do rótulo, o conjunto centrado no botão.
    let font = t.semibold(15.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ink);
    let glyph_side = 20.0;
    let group_w = glyph_side + 8.0 + galley.size().x;
    let glyph_rect = egui::Rect::from_center_size(egui::pos2(rect.center().x - group_w / 2.0 + glyph_side / 2.0, rect.center().y), vec2(glyph_side, glyph_side));
    if primary {
        paint_import_glyph(ui.painter(), glyph_rect, ink);
    } else {
        paint_camera_glyph(ui.painter(), glyph_rect, ink);
    }
    ui.painter().galley(egui::pos2(glyph_rect.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    response.clicked()
}

/// Glifo de importar: seta descendo para a bandeja da biblioteca.
fn paint_import_glyph(painter: &egui::Painter, rect: egui::Rect, ink: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, ink);
    let cx = rect.center().x;
    painter.line_segment([egui::pos2(cx, rect.top() + 1.0), egui::pos2(cx, rect.center().y + 2.0)], stroke);
    painter.line_segment([egui::pos2(cx - 4.5, rect.center().y - 2.5), egui::pos2(cx, rect.center().y + 2.0)], stroke);
    painter.line_segment([egui::pos2(cx + 4.5, rect.center().y - 2.5), egui::pos2(cx, rect.center().y + 2.0)], stroke);
    // A bandeja: base com as pontinhas viradas para cima.
    let base = rect.bottom() - 2.0;
    painter.line_segment([egui::pos2(rect.left() + 1.0, base - 4.0), egui::pos2(rect.left() + 1.0, base)], stroke);
    painter.line_segment([egui::pos2(rect.left() + 1.0, base), egui::pos2(rect.right() - 1.0, base)], stroke);
    painter.line_segment([egui::pos2(rect.right() - 1.0, base), egui::pos2(rect.right() - 1.0, base - 4.0)], stroke);
}

/// Glifo da câmera manual: corpo com o ressalto do dial e a lente.
fn paint_camera_glyph(painter: &egui::Painter, rect: egui::Rect, ink: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, ink);
    let body = egui::Rect::from_min_max(egui::pos2(rect.left() + 1.0, rect.top() + 5.0), egui::pos2(rect.right() - 1.0, rect.bottom() - 2.0));
    painter.rect_stroke(body, 3.0, stroke, egui::StrokeKind::Inside);
    // O ressalto superior (dial/prisma), deslocado como numa câmera de verdade.
    painter.line_segment([egui::pos2(rect.left() + 5.0, body.top()), egui::pos2(rect.left() + 7.0, rect.top() + 2.0)], stroke);
    painter.line_segment([egui::pos2(rect.left() + 7.0, rect.top() + 2.0), egui::pos2(rect.right() - 6.0, rect.top() + 2.0)], stroke);
    painter.line_segment([egui::pos2(rect.right() - 6.0, rect.top() + 2.0), egui::pos2(rect.right() - 4.0, body.top())], stroke);
    painter.circle_stroke(body.center(), 4.2, stroke);
    painter.circle_filled(egui::pos2(body.right() - 3.5, body.top() + 3.5), 1.1, ink);
}

pub fn show(app: &mut LightcraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    egui::Panel::right("tool_strip").exact_size(t.strip_w).resizable(false).frame(panel_frame(&t)).show(ui, |ui| {
        crate::widgets::announce_region(ui, egui::accesskit::Role::Toolbar, crate::i18n::tr("Tool strip"));
        let has_photo = app.session.active().is_some();
        // Keywords and Info sit at the bottom, ending at the bottom margin as Presets starts at the top one.
        // When the strip is too short for both groups (a short window, a large interface zoom: issue #4711),
        // they follow More instead, and the strip scrolls, so no button covers another or is out of reach.
        // A strip that comes back to scrolling (the window was made short again) starts at the top.
        let scrolled_id = ui.scope_id().with("tool-strip-scrolls");
        let was_scrolling = ui.data(|d| d.get_temp::<bool>(scrolled_id)).unwrap_or(false);
        let scrolls = top_h(button_h(ui.ctx())) + GAP + bottom_h(button_h(ui.ctx())) > ui.available_height();
        ui.data_mut(|d| d.insert_temp(scrolled_id, scrolls));
        if !scrolls {
            top_group(app, ui, &t, has_photo);
            let bottom = ui.max_rect().bottom();
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), bottom - bottom_h(button_h(ui.ctx()))), ui.max_rect().right_bottom())),
            );
            bottom_group(app, &mut child, &t, has_photo);
        } else {
            let mut area = egui::ScrollArea::vertical()
                .id_salt("tool-strip")
                .auto_shrink([false, false])
                // (a bar would cover the buttons' right edge; the wheel and the keyboard focus scroll the strip)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if !was_scrolling {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = GAP;
                top_group(app, ui, &t, has_photo);
                bottom_group(app, ui, &t, has_photo);
                reveal_focused_button(ui);
            });
        }
    });
}

/// Scrolls the strip to a button the keyboard focus has just moved to, when it is out of view: whether the focus
/// came from another strip button or from outside the strip (Shift+Tab into Info from the region after it, Tab into
/// Presets after the strip was scrolled down). Call it last in the strip's scroll body.
fn reveal_focused_button(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    if ui.is_sizing_pass() || craft::ui::runtime::measure::active(&ctx) {
        return;
    }
    let key = egui::Id::unique("tool-strip-focus");
    let now = craft::ui::runtime::focus::focused_rec(&ctx).map(|rec| rec.stop.id);
    let before = ui.data(|d| d.get_temp::<Option<egui::Id>>(key)).flatten();
    ui.data_mut(|d| d.insert_temp(key, now));
    // only a focus that has just moved, without a press (a click focuses what is under the pointer, on screen
    // already); a button that keeps the focus while the wheel scrolls it away stays scrolled away
    let Some(id) = now else { return };
    if before == Some(id) || ui.input(|i| i.pointer.any_down()) {
        return;
    }
    let Some(response) = ctx.read_response(id) else { return };
    let rect = response.rect;
    // only a button of this strip: drawn on its layer, inside what its body laid out
    if response.layer_id != ui.layer_id() || !rect.is_finite() || !ui.min_rect().expand(1.0).contains_rect(rect) || ui.clip_rect().contains_rect(rect)
    {
        return;
    }
    ui.scroll_to_rect(rect, None);
    ctx.request_discard("the keyboard focus moved to a tool-strip button out of view");
}

/// Height of the top group (Presets to More): nine buttons, two separators and the gaps between those eleven.
#[cfg(test)]
const TOP_H: f32 = 9.0 * BUTTON_H + 2.0 * SEPARATOR_H + 10.0 * GAP;

fn top_h(button_h: f32) -> f32 {
    9.0 * button_h + 2.0 * SEPARATOR_H + 10.0 * GAP
}
/// Height of a separator line.
const SEPARATOR_H: f32 = 1.0;

/// Height of the bottom group (Keywords and Info): two buttons and one gap.

fn bottom_h(button_h: f32) -> f32 {
    2.0 * button_h + GAP
}

/// Presets to More, from the top (top_h high).
fn top_group(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, has_photo: bool) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        let sz = vec2(t.strip_w, button_h(ui.ctx()));
        let presets = icon_button(ui, "presets", Icon::Presets, sz, app.ui.presets, has_photo || app.ui.presets, "Presets (Shift+P)");
        panel_menu(app, ui, &presets, Panel::Presets);
        if presets.clicked() {
            run_panel(app, ui, "panel.presets");
        }
        for (id, icon, panel, tip) in [
            ("edit", Icon::Sliders, RightPanel::Edit, "Edit (E)"),
            ("crop", Icon::Crop, RightPanel::Crop, "Crop & Geometry (C)"),
            ("remove", Icon::Eraser, RightPanel::Remove, "Remove (H)"),
            ("masking", Icon::Mask, RightPanel::Masking, "Masking (M)"),
            ("redeye", Icon::RedEye, RightPanel::RedEye, "Red Eye"),
        ] {
            let on = app.ui.right == panel || (panel == RightPanel::Edit && app.ui.right == RightPanel::Profiles);
            let response = icon_button(ui, id, icon, sz, on, has_photo || on, tip);
            panel_menu(app, ui, &response, Panel::Tools);
            if response.clicked() {
                run_panel(app, ui, &format!("panel.{id}"));
            }
            if id == "edit" {
                separator(ui, t);
            }
        }
        separator(ui, t);
        let response = icon_button(
            ui,
            "versions",
            Icon::Versions,
            sz,
            app.ui.right == RightPanel::Versions,
            has_photo || app.ui.right == RightPanel::Versions,
            "Versions (Shift+V)",
        );
        panel_menu(app, ui, &response, Panel::Tools);
        if response.clicked() {
            run_panel(app, ui, "panel.versions");
        }
        let response = icon_button(ui, "activity", Icon::Activity, sz, app.ui.right == RightPanel::Activity, true, "History & Activity (Y)");
        panel_menu(app, ui, &response, Panel::Tools);
        if response.clicked() {
            run_panel(app, ui, "panel.activity");
        }
        if icon_button(ui, "more", Icon::More, sz, false, true, "More").clicked() {
            app.ui.dialog = Some(crate::state::Dialog::About);
        }
    });
}

/// Keywords and Info.
fn bottom_group(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, has_photo: bool) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        let sz = vec2(t.strip_w, button_h(ui.ctx()));
        let response = icon_button(
            ui,
            "keywords",
            Icon::Tag,
            sz,
            app.ui.right == RightPanel::Keywords,
            has_photo || app.ui.right == RightPanel::Keywords,
            "Keywords (K)",
        );
        panel_menu(app, ui, &response, Panel::Tools);
        if response.clicked() {
            run_panel(app, ui, "panel.keywords");
        }
        let response =
            icon_button(ui, "info", Icon::Info, sz, app.ui.right == RightPanel::Info, has_photo || app.ui.right == RightPanel::Info, "Info (I)");
        panel_menu(app, ui, &response, Panel::Tools);
        if response.clicked() {
            run_panel(app, ui, "panel.info");
        }
    });
}

/// A click on a strip icon: its panel command, whose refusal (a locked workspace keeps its panels) is said in a toast.
fn run_panel(app: &mut LightcraftApp, ui: &egui::Ui, command: &str) {
    if let Err(error) = app.run(command, json!({})) {
        app.toast_error(ui.ctx(), error);
    }
}

/// The fixed tool rail remains reachable when a panel is an icon, a background tab or floating.
/// Reuse the docking commands so closing keeps the other panel and grouping remembers its place.
fn panel_menu(app: &mut LightcraftApp, ui: &mut egui::Ui, response: &egui::Response, panel: Panel) {
    let (label, open, target, target_open, target_label) = match panel {
        Panel::Presets => ("Presets", app.ui.presets, Panel::Tools, app.ui.right != RightPanel::None, "Tools"),
        _ => ("Tools", app.ui.right != RightPanel::None, Panel::Presets, app.ui.presets, "Presets"),
    };
    let can_close = open && app.ui.docking.as_ref().is_none_or(|workspace| !workspace.locked);
    let mut action = None;
    crate::panels::detail::host::context_menu(ui, response, crate::i18n::tr(label), |ui| {
        let close_name = format!("menu:panel-close-{}", panel.id());
        if crate::widgets::menu_row(ui, &close_name, Some(&close_name), crate::i18n::tr("Close panel"), None, false, can_close) {
            action = Some(json!({"operation": "close", "panel": panel}));
        }
        let group = craft::ui::menu::Menu::submenu_row_enabled(ui, crate::i18n::tr("Move to group"), can_close && target_open, |ui, _| {
            let target_name = format!("menu:panel-target-{}", target.id());
            if crate::widgets::menu_row(ui, &target_name, Some(&target_name), crate::i18n::tr(target_label), None, false, can_close && target_open) {
                action = Some(json!({"operation": "move", "panel": panel, "target": target, "zone": "center"}));
            }
        });
        if crate::panels::detail::host::live(ui) {
            crate::widgets::register_response(format!("menu:panel-group-{}", panel.id()), group.response.rect, &group.response);
        }
    });
    if let Some(params) = action
        && let Err(error) = app.run("ui.dock", params)
    {
        app.toast_error(ui.ctx(), error);
    }
}

fn separator(ui: &mut egui::Ui, t: &Tokens) {
    let (r, _) = ui.allocate_exact_size(vec2(t.strip_w - 16.0, SEPARATOR_H), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.button_border.gamma_multiply(0.7));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use crate::headless::HeadlessView;

    /// Em 411dp (Galaxy A32) os seis primeiros itens da barra inferior
    /// dividem a barra exata — nenhum cortado na borda direita — e o sétimo
    /// fica inteiro fora da tela (o fade + seta avisa que rola). A espiada
    /// A navegação mobile tem seis destinos fixos que cabem inteiros
    /// em 360dp e 411dp — sem rolagem horizontal, sem item fatiado e
    /// sem rótulo truncado (a barra de 12 itens da v11 escondia
    /// metade das ferramentas atrás de um gesto invisível).
    #[test]
    fn bottom_nav_six_fixed_destinations_fit_360_and_411() {
        // Seis destinos fixos dividem a largura exata em 360 e 411dp:
        // nenhum rola, nenhum corta, "Mais" é o último e inteiro.
        for width in [360.0, 411.0] {
            let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services::default());
            let mut view = HeadlessView::new();
            let mut widgets = vec![];
            for frame in 0..3 {
                let raw = HeadlessView::raw_input(vec2(width, 800.0), 1.0, frame as f64 / 60.0, vec![]);
                view.run(raw, |ui| show_bottom(&mut app, ui));
                widgets = crate::widgets::take_registry(&view.ctx);
            }
            let rect = |id: &str| widgets.iter().find(|(w, _)| w == id).unwrap_or_else(|| panic!("{id} not registered")).1;
            let ids = ["library", "presets", "edit", "crop", "masking", "more"];
            for (i, id) in ids.iter().enumerate() {
                let r = rect(&format!("bottomnav:{id}"));
                assert!(r.left() >= -0.01 && r.right() <= width + 0.01, "{id} cortado em {width}: {r:?}");
                assert!(r.width() >= 56.0 && r.height() >= 56.0, "{id} abaixo do alvo de toque: {r:?}");
                if i > 0 {
                    let prev = rect(&format!("bottomnav:{}", ids[i - 1]));
                    assert!((r.left() - prev.right()).abs() < 0.01, "sem buraco nem sobreposição: {prev:?} {r:?}");
                }
            }
            assert!((rect("bottomnav:more").right() - width).abs() < 0.01, "Mais encosta na borda direita");
            // Ferramenta da folha Mais não mora na barra.
            assert!(!widgets.iter().any(|(w, _)| w == "bottomnav:redeye"), "Olhos mora na folha Mais");
        }
    }

    #[test]
    fn info_ends_as_far_above_the_bottom_as_presets_starts_below_the_top() {
        let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services::default());
        let mut view = HeadlessView::new();
        let mut widgets = vec![];
        for frame in 0..3 {
            let raw = HeadlessView::raw_input(vec2(300.0, 700.0), 1.0, frame as f64 / 60.0, vec![]);
            view.run(raw, |ui| show(&mut app, ui));
            widgets = crate::widgets::take_registry(&view.ctx);
        }
        let rect = |id: &str| widgets.iter().find(|(w, _)| w == id).unwrap_or_else(|| panic!("{id} not registered")).1;
        let (presets, keywords, info) = (rect("icon:presets"), rect("icon:keywords"), rect("icon:info"));
        let (top, bottom) = (presets.top(), 700.0 - info.bottom());
        assert!((top - bottom).abs() < 0.5, "Presets starts {top} below the top, Info ends {bottom} above the bottom");
        assert_eq!(info.top() - keywords.bottom(), GAP, "the bottom buttons are spaced like the top ones");
    }

    const BUTTONS: [&str; 11] = [
        "icon:presets",
        "icon:edit",
        "icon:crop",
        "icon:remove",
        "icon:masking",
        "icon:redeye",
        "icon:versions",
        "icon:activity",
        "icon:more",
        "icon:keywords",
        "icon:info",
    ];

    /// Each strip button's rect and whether all of it shows (and takes clicks) in the window.
    fn buttons(h: &crate::headless::Headless) -> Vec<(&'static str, egui::Rect, bool)> {
        BUTTONS
            .iter()
            .map(|id| {
                let rect = crate::control::widget_rect(&h.app, id).unwrap_or_else(|| panic!("{id} not registered"));
                let hit = crate::control::widget_hit(&h.app, id).unwrap_or_else(|| panic!("{id} has no widget"));
                let shown = hit.interact_rect.intersect(h.view.ctx.content_rect());
                (*id, rect, shown.is_positive() && shown.height() >= rect.height() - 0.5)
            })
            .collect()
    }

    fn assert_no_overlap(buttons: &[(&str, egui::Rect, bool)], case: &str) {
        for pair in buttons.windows(2) {
            let ((a, ra, _), (b, rb, _)) = (pair[0], pair[1]);
            assert!(rb.top() >= ra.bottom(), "{case}: {b} {rb:?} overlaps {a} {ra:?}");
        }
    }

    /// Steps the app until the strip's buttons stop moving (its scroll is animated).
    fn settle(h: &mut crate::headless::Headless) {
        let (mut last, mut still) = (Vec::new(), 0);
        for _ in 0..60 {
            h.step();
            let now: Vec<_> = BUTTONS.iter().map(|id| crate::control::widget_rect(&h.app, id)).collect();
            still = if now == last { still + 1 } else { 0 };
            if still == 3 {
                return;
            }
            last = now;
        }
    }

    /// Turns the wheel over the strip, all the way up (`dy` > 0) or down.
    fn wheel(h: &mut crate::headless::Headless, dy: f32) {
        let over = egui::pos2(buttons(h)[0].1.center().x, h.view.ctx.content_rect().center().y);
        h.app.synthetic.push(egui::Event::PointerMoved(over));
        h.app.synthetic.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        settle(h);
        // (the pointer stays over the strip; a key press comes after the wheel's gesture has wound down)
        for _ in 0..120 {
            h.step();
        }
        settle(h);
    }

    /// The strip button with the keyboard focus, and whether all of it shows.
    fn focused_button(h: &crate::headless::Headless) -> Option<(&'static str, bool)> {
        let focused = craft::ui::runtime::focus::focused_rec(&h.view.ctx)?.stop.id;
        buttons(h)
            .into_iter()
            .find(|(id, ..)| crate::control::widget_hit(&h.app, id).is_some_and(|hit| hit.id == focused))
            .map(|(id, _, shown)| (id, shown))
    }

    /// Presses Tab (or Shift+Tab) until the focus is on `until` (`None`: until it leaves the strip), checking
    /// that each strip button the focus lands on shows in full.
    fn walk(h: &mut crate::headless::Headless, shift: bool, until: Option<&str>, case: &str) {
        let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        // (more presses than the app has focus stops before the strip)
        for _ in 0..40 {
            for pressed in [true, false] {
                h.app.synthetic.push(egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed, repeat: false, modifiers });
                h.step();
            }
            settle(h);
            let focused = focused_button(h);
            if let Some((id, shown)) = focused {
                assert!(shown, "{case}: {id} has the keyboard focus but is out of view");
            }
            if focused.map(|f| f.0) == until {
                return;
            }
        }
        panic!("{case}: the focus never reached {until:?}");
    }

    /// Issue #4711: in a window too short for both groups (the app's minimum size, or a large interface
    /// zoom), the buttons overlapped and More was drawn under Keywords. Now no button covers another, from the
    /// first frame, and each one shows, at the top or once the strip is scrolled down.
    #[test]
    fn in_a_short_strip_no_button_covers_another_and_each_can_be_reached() {
        for (size, zoom) in [([900.0, 560.0], 1.0), ([1280.0, 800.0], 1.5), ([1600.0, 1000.0], 2.0), ([1600.0, 1000.0], 1.0)] {
            let case = format!("{}x{} at zoom {zoom}", size[0], size[1]);
            let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services::default());
            app.ui.settings.gpu = false;
            let mut h = crate::headless::Headless::new(app, size, 1.0);
            h.view.ctx.set_zoom_factor(zoom);
            for frame in 0..4 {
                h.step();
                if crate::control::widget_rect(&h.app, "icon:info").is_some() {
                    assert_no_overlap(&buttons(&h), &format!("{case}, frame {frame}"));
                }
            }
            let before = buttons(&h);
            assert!(before[0].2, "{case}: Presets shows");
            let (presets, more) = (before[0].1, before[8].1);
            assert!(more.bottom() - presets.top() >= TOP_H - 0.5, "{case}: Presets to More keeps its height (touch buttons may be taller)");
            wheel(&mut h, -2000.0);
            let after = buttons(&h);
            for ((id, _, shown_before), (_, _, shown_after)) in before.iter().zip(&after) {
                assert!(*shown_before || *shown_after, "{case}: {id} never shows");
            }
            if size == [1600.0, 1000.0] && zoom == 1.0 {
                // with room for both groups the layout is as before: nothing scrolls, and Info ends as far above
                // the strip's bottom as Presets starts below its top
                assert!(before.iter().all(|b| b.2), "{case}: every button shows");
                assert_eq!(before.iter().map(|b| b.1).collect::<Vec<_>>(), after.iter().map(|b| b.1).collect::<Vec<_>>(), "{case}: nothing scrolls");
                let strip = h.view.ctx.content_rect(); // (the strip runs from under the top bar to the window's bottom)
                let (top, bottom) = (presets.top() - Tokens::get(&h.view.ctx).top_bar_h, strip.bottom() - before[10].1.bottom());
                assert!((top - bottom).abs() < 0.5, "{case}: Presets starts {top} below the strip's top, Info ends {bottom} above its bottom");
            }
        }
    }

    /// In a strip that scrolls, a press near a button's right edge goes to the button: no scroll bar is drawn over it.
    #[test]
    fn in_a_short_strip_the_right_edge_of_a_button_takes_its_click() {
        let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
        app.ui.settings.gpu = false;
        let mut h = crate::headless::Headless::new(app, [900.0, 560.0], 1.0);
        settle(&mut h);
        let crop = buttons(&h)[2].1;
        let at = egui::pos2(crop.right() - 4.0, crop.center().y);
        h.app.synthetic.push(egui::Event::PointerMoved(at));
        settle(&mut h);
        for pressed in [true, false] {
            h.app.synthetic.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(&mut h);
        assert_eq!(h.app.ui.right, RightPanel::Crop, "the press at {at:?} opens Crop");
    }

    /// A strip scrolled down, then made tall enough for both groups, then short again, starts again at the top,
    /// with Presets in view.
    #[test]
    fn a_strip_that_scrolls_again_starts_at_the_top() {
        let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services::default());
        app.ui.settings.gpu = false;
        let mut h = crate::headless::Headless::new(app, [900.0, 560.0], 1.0);
        settle(&mut h);
        wheel(&mut h, -2000.0);
        assert!(!buttons(&h)[0].2, "scrolled down, Presets is out of view");
        h.size = vec2(900.0, 1000.0);
        settle(&mut h);
        assert!(buttons(&h).iter().all(|b| b.2), "tall enough, every button shows");
        h.size = vec2(900.0, 560.0);
        settle(&mut h);
        assert!(buttons(&h)[0].2, "short again, the strip starts at the top");
    }

    /// In a strip too short for both groups, the keyboard focus is never on a button out of sight: not on a walk
    /// down the strip, not on Shift+Tab into Info from the region after the strip while it shows its top, and not on
    /// Tab into Presets while the strip is scrolled down.
    #[test]
    fn in_a_short_strip_the_focused_button_is_brought_into_view() {
        // (with a photo open, so every button takes the focus)
        let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
        assert!(app.session.active().is_some(), "the demo opens a photo");
        app.ui.settings.gpu = false;
        let mut h = crate::headless::Headless::new(app, [900.0, 560.0], 1.0);
        settle(&mut h);
        assert!(!buttons(&h)[10].2, "Info starts out of view");
        walk(&mut h, false, Some("icon:info"), "Tab down the strip");
        walk(&mut h, false, None, "Tab out of the strip");
        wheel(&mut h, 2000.0);
        assert!(!buttons(&h)[10].2, "Info is out of view again");
        walk(&mut h, true, Some("icon:info"), "Shift+Tab into Info from after the strip");
        walk(&mut h, true, None, "Shift+Tab up and out of the strip");
        wheel(&mut h, -2000.0);
        assert!(!buttons(&h)[0].2, "Presets is out of view");
        walk(&mut h, false, Some("icon:presets"), "Tab into Presets from before the strip");
    }
}

#[cfg(test)]
mod intrinsic_reservation_tests {
    use super::*;
    use crate::headless::HeadlessView;

    #[test]
    fn intrinsic_extent_matches_actual_panel_with_and_without_overflow() {
        for width in [1025.0, 1400.0] {
            for scale in [1.0, 1.25, 2.0] {
                for child_width in [32.0, 48.0] {
                    for stroke in [0.0, 1.0, 2.0] {
                        let mut view = HeadlessView::new();
                        for frame_index in 0..3 {
                            let raw = HeadlessView::raw_input(vec2(width, 768.0), scale, frame_index as f64 / 60.0, vec![]);
                            view.run(raw, |ui| {
                                let frame = egui::Frame::NONE.stroke(egui::Stroke::new(stroke, egui::Color32::GRAY));
                                let expected = centered_reservation(48.0, child_width, frame_with_separator(frame, ui.style()));
                                let root = ui.available_rect_before_wrap();
                                egui::Panel::right("intrinsic-regression").exact_size(48.0).resizable(false).frame(frame).show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.allocate_exact_size(vec2(child_width, 40.0), egui::Sense::hover());
                                    });
                                });
                                let actual = root.right() - ui.available_rect_before_wrap().right();
                                assert_eq!(actual, expected, "width={width} scale={scale} child={child_width} stroke={stroke}");
                                if child_width == 32.0 {
                                    assert_eq!(actual, 48.0, "a non-overflowing child must not receive a parity offset");
                                }
                            });
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn presentation_footprint_is_unchanged_on_both_end_sides() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let width = Tokens::get(&ctx).strip_w;
        let extent = shell_extent(&ctx);
        for outer in [1025.0, 1400.0] {
            for rtl in [false, true] {
                let slot = if rtl {
                    egui::Rect::from_min_max(egui::pos2(0.0, 42.0), egui::pos2(extent, 768.0))
                } else {
                    egui::Rect::from_min_max(egui::pos2(outer - extent, 42.0), egui::pos2(outer, 768.0))
                };
                let rect = presentation_rect(slot, width, rtl);
                assert_eq!(rect.width(), width);
                assert_eq!((rect.top(), rect.bottom()), (slot.top(), slot.bottom()));
                if rtl {
                    assert_eq!((rect.left(), rect.right()), (0.0, width));
                } else {
                    assert_eq!((rect.left(), rect.right()), (outer - width, outer));
                }
            }
        }
    }
}
