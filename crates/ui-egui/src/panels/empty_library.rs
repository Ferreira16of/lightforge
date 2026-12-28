//! A library with no photos yet: what the grid and the Detail view show instead of a dead end,
//! with Import Photos… and Import Lightroom Catalog… as buttons, and the view it opens on.

use egui::Rect;
use serde_json::json;

use super::EmptyAction;
use crate::LightcraftApp;
use crate::shortcuts::Keymap;
use crate::theme::Tokens;

/// The library holds no photos: none, or only ones in Recently Deleted or browsed under Local.
pub fn is_empty(session: &lightcraft_engine::Session) -> bool {
    !session.catalog.photos().any(|p| p.in_library())
}

/// What is shown is the empty library: not a folder browsed under Local nor Recently Deleted,
/// whose photos aren't in the library but are on screen.
pub fn shown(session: &lightcraft_engine::Session) -> bool {
    use lightcraft_engine::LibrarySource;
    !matches!(session.source, LibrarySource::Folder | LibrarySource::RecentlyDeleted) && is_empty(session)
}

/// At launch, an empty library opens on a grid with the sidebar, where the way in is (Detail had
/// only "Choose a photo in the grid" to say): the grid last on show, Photo Grid or Square Grid.
/// A library with photos opens as left. The desktop host calls this before it notes what its settings file holds, so
/// the switch isn't saved for its own sake.
pub fn open_on_empty_library(app: &mut LightcraftApp) {
    if is_empty(&app.session) {
        app.ui.view = app.ui.grid();
        app.ui.left_panel = true;
    }
}

/// The line under the buttons: dropping works anywhere in the window, and the shortcut is the
/// one Import Photos… is bound to now, written as menus write it.
pub fn hint(keymap: &Keymap, mac: bool) -> String {
    // Android has no window to drop onto and no keyboard shortcut: the way
    // in is the Import Photos button (the system photo picker) or sharing
    // a photo to Lightforge from the gallery.
    if cfg!(target_os = "android") {
        return crate::i18n::tr("or share a photo to Lightforge from your gallery").to_string();
    }
    // the browser build reads dropped files, not folders
    let drop = if cfg!(target_arch = "wasm32") {
        crate::i18n::tr("or drop photos into this window")
    } else {
        crate::i18n::tr("or drop photos and folders into this window")
    };
    match crate::shortcuts::shortcut_of(keymap, "file.addPhotos") {
        Some(sc) => format!("{drop} · {}", crate::menubar::shortcut_text(sc, mac)),
        None => drop.to_string(),
    }
}

/// The grid's second line when a view with no photos is not the empty library (an empty album, say):
/// the way in is File → Import Photos…, with the shortcut that command is bound to now, written as
/// menus write it. With no shortcut the sentence leaves it out.
pub fn no_photos_body(keymap: &Keymap, mac: bool) -> String {
    match crate::shortcuts::shortcut_of(keymap, "file.addPhotos") {
        Some(sc) => {
            crate::i18n::tr_format!("Import photos with File → Import Photos… ({}), or drop them here", crate::menubar::shortcut_text(sc, mac))
        }
        None => crate::i18n::tr("Import photos with File → Import Photos…, or drop them here").to_string(),
    }
}

const IMPORT_PHOTOS: EmptyAction = EmptyAction { command: "file.addPhotos", label: "Import Photos…", widget: "button:emptyImportPhotos" };
const IMPORT_LIGHTROOM: EmptyAction =
    EmptyAction { command: "file.importLightroom", label: "Import Lightroom Catalog…", widget: "button:emptyImportLightroom" };

/// The empty library's message and buttons, centred in `rect`. A click runs the command as its
/// menu item does; a refusal shows as a toast.
pub fn show(app: &mut LightcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = Tokens::get(ui.ctx());
    show_in(app, ui, &t, rect);
}

/// A biblioteca vazia em janela de celular (retrato ou paisagem): a
/// tela de abertura do Lightforge, desenhada como tal — placa da
/// bigorna, título grande à esquerda, os três primeiros passos com os
/// nomes reais do app (Importe, Revele, Compartilhe) e nenhuma ação
/// duplicada: quem importa/fotografa é o dock de ações encaixado acima
/// da navegação inferior. A v8 era um texto pequeno boiando no meio de
/// um preto vazio, com botão azul genérico e dica de desktop
/// ("arraste… Ctrl+Shift+I") — reprovada no Galaxy A32.
fn show_mobile(ui: &mut egui::Ui, t: &Tokens, rect: Rect) {
    use crate::mobile_shell as forge;
    // Fundo carvão quente, um tom acima do preto puro: a tela tem
    // superfície, não um buraco. A foto, quando existir, continua no
    // canvas neutro do tema (cor se julga em neutro).
    ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(0x0D, 0x0B, 0x09));
    let landscape = rect.width() > rect.height() * 1.4;
    let margin = if landscape { 32.0 } else { 24.0 };
    let content_w = (rect.width() - margin * 2.0).min(if landscape { 820.0 } else { 430.0 });
    let left = rect.center().x - content_w / 2.0;
    // Altura do bloco em retrato, para centrá-lo um pouco acima do meio
    // (o dock e a navegação pesam embaixo; o olho pousa no título).
    // Compacto quando a altura útil não paga o bloco cheio (360x740,
    // paisagem curta): encolhe respiros em vez de nascer sob o dock.
    let compacto = rect.height() < if landscape { 280.0 } else { 540.0 };
    let block_h = if landscape { 252.0 } else if compacto { 430.0 } else { 512.0 };
    let top = (rect.center().y - block_h / 2.0 - if landscape { 0.0 } else { 16.0 })
        .clamp(rect.top() + 12.0, (rect.bottom() - block_h - 8.0).max(rect.top() + 12.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("lightforge-empty-library")
            .max_rect(Rect::from_min_size(egui::pos2(left, top), egui::vec2(content_w, block_h))),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing.y = 0.0;
    if landscape {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 40.0;
            let esquerda = (content_w * 0.52).min(400.0);
            let direita = (content_w - esquerda - 40.0).max(200.0);
            ui.vertical(|ui| {
                ui.set_width(esquerda);
                brand_row(ui, t);
                ui.add_space(20.0);
                title_body(ui, t, esquerda);
            });
            ui.vertical(|ui| {
                ui.set_width(direita);
                steps(ui, t);
            });
        });
    } else {
        brand_row(ui, t);
        ui.add_space(if compacto { 16.0 } else { 28.0 });
        title_body(ui, t, content_w);
        ui.add_space(if compacto { 18.0 } else { 32.0 });
        steps(ui, t);
        if cfg!(target_os = "android") {
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(crate::i18n::tr("or share a photo to Lightforge from your gallery"))
                    .font(t.font(13.0))
                    .color(forge::FORGE_INK_DIM),
            );
        }
    }
}

/// Placa da bigorna + nome do app e da tela, em caixa alta âmbar.
fn brand_row(ui: &mut egui::Ui, t: &Tokens) {
    use crate::mobile_shell as forge;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let (plate, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
        forge::paint_brand_plate(ui.painter(), plate);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add_space(6.0);
            ui.label(egui::RichText::new("LIGHTFORGE").font(t.semibold(13.0)).color(forge::FORGE_AMBER));
            ui.label(
                egui::RichText::new(crate::i18n::tr("Library").to_uppercase()).font(t.semibold(11.0)).color(forge::FORGE_INK_DIM),
            );
        });
    });
}

/// Título e texto da biblioteca vazia, à esquerda, com sistema
/// tipográfico: 27 semibold / 15,5 regular, respiro de verdade.
fn title_body(ui: &mut egui::Ui, t: &Tokens, width: f32) {
    use crate::mobile_shell as forge;
    ui.set_max_width(width);
    ui.label(
        egui::RichText::new(crate::i18n::tr("Your library is empty")).font(t.semibold(27.0)).color(forge::FORGE_INK),
    );
    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(crate::i18n::tr(
            "Photos you import show up here. Nothing is copied or moved unless you choose to.",
        ))
        .font(t.font(15.5))
        .color(forge::FORGE_INK_DIM),
    );
}

/// Os três primeiros passos, numerados, com os verbos do próprio app.
fn steps(ui: &mut egui::Ui, t: &Tokens) {
    let rows: [(&str, &str); 3] = [
        ("Import", "Bring photos from your gallery, or shoot with the manual camera."),
        ("Edit", "Exposure, colour and masks — the original stays untouched."),
        ("Share", "Export sized for wherever the photo goes next."),
    ];
    for (i, (title, body)) in rows.iter().enumerate() {
        if i > 0 {
            ui.add_space(10.0);
        }
        step_row(ui, t, i + 1, title, body);
    }
}

fn step_row(ui: &mut egui::Ui, t: &Tokens, number: usize, title: &str, body: &str) {
    use crate::mobile_shell as forge;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 58.0), egui::Sense::hover());
    let title = crate::i18n::tr(title);
    let body = crate::i18n::tr(body);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, format!("{number}. {title} — {body}"))
    });
    ui.painter().rect_filled(rect, 14.0, egui::Color32::from_rgb(0x17, 0x13, 0x0F));
    ui.painter().rect_stroke(rect, 14.0, egui::Stroke::new(1.0, forge::FORGE_STROKE), egui::StrokeKind::Inside);
    // Número em círculo de fio laranja: o passo é da forja, não um
    // marcador genérico de lista.
    let centre = egui::pos2(rect.left() + 30.0, rect.center().y);
    ui.painter().circle_stroke(centre, 14.0, egui::Stroke::new(1.5, forge::FORGE_ORANGE));
    ui.painter().text(
        centre,
        egui::Align2::CENTER_CENTER,
        number.to_string(),
        t.semibold(14.0),
        forge::FORGE_AMBER,
    );
    let text_x = rect.left() + 58.0;
    let text_w = rect.right() - text_x - 16.0;
    let title_galley = ui.painter().layout_no_wrap(title.to_string(), t.semibold(15.0), forge::FORGE_INK);
    let mut job = egui::text::LayoutJob::simple(body.to_string(), t.font(13.0), forge::FORGE_INK_DIM, text_w);
    job.halign = egui::Align::LEFT;
    let body_galley = ui.painter().layout_job(job);
    let block_h = title_galley.size().y + 3.0 + body_galley.size().y;
    let text_top = rect.center().y - block_h / 2.0;
    ui.painter().galley(egui::pos2(text_x, text_top), title_galley, forge::FORGE_INK);
    ui.painter().galley(egui::pos2(text_x, text_top + 21.0), body_galley, forge::FORGE_INK_DIM);
}

/// `show` with its text in the colours of `t`: the Detail view's, on its Loupe Background.
pub fn show_in(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, rect: Rect) {
    // Janela de celular: a abertura desenhada do Lightforge, sem os
    // botões duplicados do estado vazio desktop (o dock de ações é
    // quem importa/fotografa, encaixado acima da navegação).
    if crate::mobile_shell::action_dock_height(ui.ctx()) > 0.0 {
        show_mobile(ui, t, rect);
        return;
    }
    // the browser build can't read a Lightroom catalog from disk, and on
    // Android there is no catalog file to pick either: only offer what works
    let actions: &[EmptyAction] = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
        &[IMPORT_PHOTOS]
    } else {
        &[IMPORT_PHOTOS, IMPORT_LIGHTROOM]
    };
    let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
    let hint = hint(&app.ui.settings.keymap, mac);
    let clicked = super::empty_state_in(
        ui,
        t,
        rect,
        ["Your library is empty", "Photos you import show up here. Nothing is copied or moved unless you choose to."],
        actions,
        Some(&hint),
    );
    if let Some(command) = clicked
        && let Err(e) = app.run(command, json!({}))
    {
        app.toast_error(ui.ctx(), e);
    }
}
