//! Compact chrome for narrow screens (phones and other windows under [`MOBILE_WIDTH`]):
//! a short header, a horizontally scrolling tool bar and a bottom sheet for the panels.
//!
//! Desktop panels assume a wide window (toolbar column + 250-520 pt dock next to the
//! canvas). On a 360 pt wide phone they leave no room for the document, so below
//! [`MOBILE_WIDTH`] the app shows this chrome instead. Every button here drives the same
//! commands, tools and panel bodies as the desktop layout: nothing is a mock and nothing
//! hides a feature, it is just packed for touch.

use egui::{Align2, Rect, RichText, Sense, StrokeKind, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::state::Tool;
use crate::theme::Tokens;
use crate::{NivetaApp, icons, widgets};

/// Content width below which the mobile chrome replaces the desktop panels. Phones
/// (360-430 pt wide) get the compact layout; 800 pt and up keeps the desktop one (the
/// Help-menu search test covers a narrow 800 pt window, so the breakpoint stays below it).
pub const MOBILE_WIDTH: f32 = 720.0;

/// The Android shell runs true immersive fullscreen: `immersive.rs` hides the
/// status/navigation bars (with transient-by-swipe behaviour), so the surface
/// already spans the whole display. No manual status-bar clearance is needed —
/// keeping it would leave a dead 30pt band above the header. Desktop is 0 too.
#[cfg(target_os = "android")]
const SAFE_TOP: f32 = 0.0;
#[cfg(not(target_os = "android"))]
const SAFE_TOP: f32 = 0.0;

/// Whether the compact mobile chrome is in charge this frame.
pub fn is_mobile(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < MOBILE_WIDTH
}

/// Which dock group the bottom sheet shows (`None` = the canvas has the whole screen).
/// The groups are [`crate::dock::Group`], so the sheet shares the desktop dock's content
/// and tab state instead of copying it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileUi {
    pub panel: Option<crate::dock::Group>,
    /// The full tool grid is open over the canvas.
    pub tools_open: bool,
    /// Filter text for the tool list (cleared whenever the sheet opens or a tool is picked).
    pub tools_filter: String,
    /// Whether the Transform group of the overflow menu is open (it collapses again
    /// every time the menu opens).
    pub transform_open: bool,
}

/// A two-finger gesture over the canvas: pan and pinch it, never paint with it. Returns the
/// gesture when at least two fingers are down with their centre on `rect`.
pub fn two_finger(ctx: &egui::Context, rect: egui::Rect) -> Option<egui::MultiTouchInfo> {
    ctx.input(|i| i.multi_touch()).filter(|m| m.num_touches >= 2 && rect.contains(m.center_pos))
}

/// Compact header: Home, the document title, undo, redo, export and an overflow menu.
/// Everything else lives one tap away in the command palette or the
/// overflow menu, so no menu bar has to fit in 360 pt. With no document open only the title
/// and the overflow menu stay: Home and export need an editable document.
pub fn header(app: &mut NivetaApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    egui::Panel::top("mobile_header")
        .exact_size(52.0 + SAFE_TOP)
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin { left: 4, right: 8, top: SAFE_TOP as i8, bottom: 0 }))
        .show(ui, |ui| {
            // Right to left: the overflow button hugs the right edge and the title takes
            // whatever the buttons leave, so no button ever falls off the screen.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let has_doc = app.session.active().is_some();
                let more = icons::button(ui, "ellipsis", 48.0, false, tl!("Options"));
                // The menu is closed: the transform group starts collapsed every time.
                if !egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more)) {
                    app.ui.mobile.transform_open = false;
                }
                if has_doc {
                    // No save picker on phones: saving happens automatically
                    // (autosave + on exit), so the header offers Export instead. Transform
                    // confirm/cancel stay in the floating pill, not duplicated up here.
                    let export_on = crate::menus::is_enabled(app, "file.export.exportAs");
                    if ui.add_enabled_ui(export_on, |ui| widgets::secondary_button(ui, tl!("Export"), 64.0)).inner.clicked() {
                        crate::mobile_export::open(app);
                    }
                    for (icon, label, command) in [("redo-2", tl!("Redo"), "edit.redo"), ("undo-2", tl!("Undo"), "edit.undo")] {
                        let enabled = crate::menus::is_enabled(app, command);
                        let button = ui.add_enabled_ui(enabled, |ui| icons::button_with_icon_size(ui, icon, HISTORY_BTN, 20.0, false, label)).inner;
                        button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
                        if button.clicked() {
                            let _ = crate::menus::invoke(app, ui.ctx(), command, json!({}));
                        }
                    }
                }
                let title =
                    app.session.active().map(|st| format!("{}{}", st.doc.name, if st.is_dirty() { " *" } else { "" })).unwrap_or_else(|| "Niveta".into());
                // The title is what the buttons leave: a container of its own, so the
                // long file name is truncated instead of pushing the buttons off screen.
                let title_w = (ui.available_width() - if has_doc { HOME_BTN + 4.0 } else { 0.0 }).max(24.0);
                ui.allocate_ui_with_layout(vec2(title_w, 48.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(title).color(t.text).size(13.0)).truncate());
                });
                if has_doc {
                    // Same toggle as the desktop options bar's Home button, touch-sized:
                    // going Home snapshots first on picker-less builds, where nothing
                    // else saves before a background kill (see `chrome_ui::home_button`).
                    let n = app.session.documents().len();
                    let on = app.ui.chrome.shows_home(n, app.session.prefs().general.auto_show_home_screen);
                    if icons::button_with_icon_size(ui, "house", HOME_BTN, 22.0, on, tl!("Home")).clicked() {
                        if !on && app.services.file_dialog.is_none() {
                            crate::prefs_ui::autosave_now(app);
                        }
                        app.ui.chrome.home = if on { None } else { Some(n) };
                    }
                }
                // The menu hangs from the header's bottom edge, so it never covers the
                // header itself, and it keeps to the right, so the brush size below
                // stays visible.
                egui::Popup::menu(&more)
                    .at_position(ui.max_rect().right_bottom())
                    .align(egui::RectAlign { parent: egui::Align2::RIGHT_TOP, child: egui::Align2::RIGHT_TOP })
                    // A click inside the menu does not close it: the transform group
                    // opens in place, and the rows close the menu themselves.
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_min_width(MENU_W);
                        // Rows sit close together like the desktop menus': the old 44 + 4
                        // spacing made the rows overflow a phone screen.
                        ui.spacing_mut().item_spacing.y = MENU_GAP;
                        menu_item(ui, app, tl!("New…"), "file.new");
                        // Same as the Home-screen button: a build with no picker explains
                        // instead of flashing "cancelled".
                        if ui
                            .add_enabled(crate::menus::is_enabled(app, "file.open"), egui::Button::new(tl!("Open…")).min_size(vec2(MENU_W, MENU_ROW_H)))
                            .clicked()
                        {
                            app.open_interactive();
                            ui.close();
                        }
                        menu_item(ui, app, tl!("Save As…"), "file.saveAs");
                        // File › Revert: back to the file the photograph came from, edits undone
                        // as one history step. Dirty documents get the discard prompt first.
                        menu_item(ui, app, tl!("Restore Original"), "file.revert");
                        ui.separator();
                        transform_group(ui, app);
                        ui.separator();
                        menu_item(ui, app, tl!("Fit on Screen"), "view.fitOnScreen");
                        search_field(ui, app);
                    });
            });
        });
}

/// Overflow menu geometry: wide enough for the longest label, rows at 40 + 2 gap (the old 44 + 4
/// pushed the last items off a 360x800 phone) without dropping below the comfortable tap size.
const MENU_W: f32 = 280.0;
const MENU_ROW_H: f32 = 40.0;
const MENU_GAP: f32 = 2.0;
/// The Home button's touch size.
const HOME_BTN: f32 = 48.0;
/// Touch-sized history controls in the compact header.
const HISTORY_BTN: f32 = 44.0;
/// The search field's inner padding: the magnifier keeps this distance from the frame.
const SEARCH_PAD: f32 = 8.0;

/// A menu row: the full menu width, so every row sits on the same left axis.
fn menu_item(ui: &mut egui::Ui, app: &mut NivetaApp, label: &str, id: &str) {
    if ui.add_enabled(crate::menus::is_enabled(app, id), egui::Button::new(label).min_size(vec2(MENU_W, MENU_ROW_H))).clicked() {
        run_command(app, ui.ctx(), id);
        ui.close();
    }
}

/// Run a command and report what went wrong in the status bar.
fn run_command(app: &mut NivetaApp, ctx: &egui::Context, id: &str) {
    if let Err(e) = crate::menus::invoke(app, ctx, id, json!({})) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// The transform commands share one row: the list opens in place, so eight rows do
/// not eat the screen. The whole group is greyed out when nothing can be transformed.
fn transform_group(ui: &mut egui::Ui, app: &mut NivetaApp) {
    let t = Tokens::get(ui.ctx());
    let transforms = [
        (tl!("Free Transform"), "edit.freeTransform"),
        (tl!("Scale"), "edit.transform.scale"),
        (tl!("Rotate"), "edit.transform.rotate"),
        (tl!("Skew"), "edit.transform.skew"),
        (tl!("Distort"), "edit.transform.distort"),
        (tl!("Perspective"), "edit.transform.perspective"),
        (tl!("Warp"), "edit.transform.warp"),
        (tl!("Transform Selection"), "select.transformSelection"),
    ];
    let can_transform = transforms.iter().any(|(_, id)| crate::menus::is_enabled(app, id));
    ui.add_enabled_ui(can_transform, |ui| {
        let open = app.ui.mobile.transform_open;
        let resp = ui.add(egui::Button::new(tl!("Transform")).min_size(vec2(MENU_W, MENU_ROW_H)));
        // The chevron says the row opens a list of its own.
        let chevron = Rect::from_center_size(resp.rect.right_center() - vec2(16.0, 0.0), vec2(16.0, 16.0));
        let tint = if ui.is_enabled() { t.text_dim } else { t.text_faint };
        icons::paint(ui, chevron, if open { "chevron-down" } else { "chevron-right" }, 16.0, tint);
        if resp.clicked() {
            app.ui.mobile.transform_open = !open;
        }
        if open {
            // The list sits on the menu's left axis, like every other row.
            for (label, id) in transforms {
                menu_item(ui, app, label, id);
            }
        }
    });
}

/// The command palette opens from a search field at the bottom of the menu: a darker
/// frame with a magnifier, on the same left axis as the rows above it.
fn search_field(ui: &mut egui::Ui, app: &mut NivetaApp) {
    let t = Tokens::get(ui.ctx());
    let label = tl!("Search commands, tools and panels…");
    egui::Frame::new()
        .fill(t.field)
        .stroke(egui::Stroke::new(1.0, t.field_border))
        .corner_radius(t.radius_sm)
        // The magnifier keeps its distance from the frame's edge, the way the palette's
        // field keeps its text away from its own.
        .inner_margin(egui::Margin { left: SEARCH_PAD as i8, right: 0, top: 6, bottom: 6 })
        .show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(MENU_W - SEARCH_PAD, 22.0), Sense::click());
            let icon = Rect::from_min_size(pos2(rect.left(), rect.center().y - 8.0), vec2(16.0, 16.0));
            icons::paint(ui, icon, "search", 16.0, t.text_faint);
            let text_x = icon.right() + 8.0;
            let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), egui::FontId::proportional(13.0), t.text_dim);
            job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - text_x - 8.0).max(1.0));
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, t.text_dim);
            if resp.clicked() {
                app.ui.palette_open = true;
                ui.close();
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        });
}

/// The active tool's options, horizontally scrollable: single-line container with smooth
/// horizontal scrolling and hidden scrollbar so controls are never clipped abruptly.
pub fn options_strip(app: &mut NivetaApp, ui: &mut egui::Ui) {
    if app.session.active().is_none() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    egui::Panel::top("mobile_options").exact_size(48.0).frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(8, 0))).show(ui, |ui| {
        let rest = ui.available_width().max(80.0);
        egui::ScrollArea::horizontal()
            .id_salt("mobile-options-scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_width(rest)
            .show(ui, |ui| {
                // `horizontal` sized the row to its content and pinned it to the strip's
                // top edge; centered allocates the strip's height and aligns the controls
                // with the header's, like the desktop bar's own `horizontal_centered`.
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if app.ui.transform.is_some() {
                        crate::transform_tool::mobile_options_bar(app, ui);
                    } else {
                        crate::panels::options_content(app, ui);
                    }
                    ui.add_space(24.0);
                });
            });
    });
}

/// The edit whose confirm and cancel actions the floating pill shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PillMode {
    Transform,
    Crop,
    Text,
}

/// Floating pill centered at the bottom of the canvas for the active edit's confirm and
/// cancel actions: transform, a pending crop, or inline type editing.
pub fn floating_pill(app: &mut NivetaApp, ctx: &egui::Context) {
    if !is_mobile(ctx) || app.session.active().is_none() {
        return;
    }
    let mode = if app.ui.transform.is_some() {
        PillMode::Transform
    } else if app.ui.text_edit.is_some() {
        PillMode::Text
    } else if app.ui.crop_rect.is_some() {
        PillMode::Crop
    } else {
        return;
    };
    let screen = ctx.content_rect();
    let offset_y = if app.ui.mobile.panel.is_some() { -(screen.height() * 0.45).clamp(260.0, 420.0) - 16.0 } else { -76.0 };
    egui::Area::new(egui::Id::new("mobile-edit-pill")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, offset_y)).show(ctx, |ui| {
        let t = Tokens::get(ui.ctx());
        egui::Frame::popup(ui.style())
            .fill(t.chrome)
            .stroke(egui::Stroke::new(1.0, t.separator))
            .corner_radius(20.0)
            .inner_margin(egui::Margin::symmetric(14, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let warping = app.ui.transform.as_ref().is_some_and(|t| t.warp.is_some());
                    let (cancel_tip, cancel_label) = match mode {
                        PillMode::Transform => (if warping { tl!("Cancel warp (Esc)") } else { tl!("Cancel transform (Esc)") }, "Cancel transform"),
                        PillMode::Crop => (tl!("Cancel current crop operation  (Esc)"), "Cancel crop"),
                        PillMode::Text => (tl!("Cancel any current edits (Esc)"), "Cancel text"),
                    };
                    let cancel_btn = icons::button_with_icon_size(ui, "ban", 36.0, 20.0, false, cancel_tip);
                    cancel_btn.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, cancel_label));
                    if cancel_btn.clicked() {
                        match mode {
                            PillMode::Transform => crate::transform_tool::cancel(app),
                            PillMode::Crop => {
                                app.ui.crop_rect = None;
                                app.ui.crop_angle = 0.0;
                            }
                            PillMode::Text => crate::type_tool::cancel(app),
                        }
                    }
                    widgets::vline(ui, 20.0);
                    let key = crate::shortcuts::pretty(if mode == PillMode::Text { "Cmd+Enter" } else { "Enter" });
                    let commit_tip = match mode {
                        PillMode::Transform if warping => crate::i18n::fmt(tl!("Commit warp ({key})"), &[("key", &key)]),
                        PillMode::Transform => crate::i18n::fmt(tl!("Commit transform ({key})"), &[("key", &key)]),
                        PillMode::Crop => crate::i18n::fmt(tl!("Commit current crop operation  ({key})"), &[("key", &key)]),
                        PillMode::Text => crate::i18n::fmt(tl!("Commit any current edits ({key})"), &[("key", &key)]),
                    };
                    let commit_label = match mode {
                        PillMode::Transform => "Commit transform",
                        PillMode::Crop => "Commit crop",
                        PillMode::Text => "Commit text",
                    };
                    let commit_btn = icons::button_with_icon_size(ui, "check", 36.0, 20.0, false, &commit_tip);
                    commit_btn.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, commit_label));
                    if commit_btn.clicked() {
                        match mode {
                            PillMode::Transform => crate::transform_tool::commit(app),
                            PillMode::Crop => crate::canvas::commit_crop(app),
                            PillMode::Text => crate::type_tool::commit(app),
                        }
                    }
                });
            });
    });
}

/// Temp-data namespaces of the two long-press cards: the bottom bar's and the tool grid's,
/// which can both be on screen.
const FAV_ROW: &str = "mobile-fav";
const GRID_ROW: &str = "mobile-grid";

/// Hold that turns a touch press on a tool button into its variant card (the desktop
/// toolbar's flyout delay). A tap must never open the card.
const HOLD_SECS: f64 = 0.35;

/// Touch tool button behaviour, shared by the bottom bar and the tool grid: a tap selects
/// the tool (returns `true`); a [`HOLD_SECS`] hold opens the variant card above the button
/// instead and the release that ends it selects nothing. A press away from the card closes
/// it, and moving off the button before the hold is up cancels it (egui drops
/// `is_pointer_button_down_on` past its click distance), so no gesture leaves a stale card.
/// `row` keeps the two rows' cards apart.
fn tool_press(app: &mut NivetaApp, ui: &mut egui::Ui, resp: &egui::Response, tool: Tool, subtools: &[Tool], row: &str) -> bool {
    let held_id = egui::Id::new((row, "held"));
    let card_id = egui::Id::new((row, "card"));
    if ui.input(|i| i.pointer.any_pressed()) {
        ui.data_mut(|d| d.remove::<Tool>(held_id));
        // Touch's click-outside: a press on a card row keeps the card, any other dismisses it.
        if let Some(rect) = ui.data(|d| d.get_temp::<Rect>(card_id.with("rect")))
            && ui.input(|i| i.pointer.press_origin().is_some_and(|p| !rect.contains(p)))
        {
            ui.data_mut(|d| d.remove::<Tool>(card_id));
        }
    }
    let held_for = resp.is_pointer_button_down_on().then(|| ui.input(|i| i.pointer.press_start_time().map(|t0| i.time - t0))).flatten();
    if subtools.len() > 1
        && let Some(seconds) = held_for
        && seconds < HOLD_SECS
    {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(HOLD_SECS - seconds));
    }
    if held_for.is_some_and(|seconds| seconds >= HOLD_SECS) {
        ui.data_mut(|d| d.insert_temp(held_id, tool));
        if subtools.len() > 1 {
            ui.data_mut(|d| d.insert_temp(card_id, tool));
        }
        ui.ctx().request_repaint();
    }
    let held = ui.data(|d| d.get_temp::<Tool>(held_id)) == Some(tool);
    if held && ui.data(|d| d.get_temp::<Tool>(card_id)) != Some(tool) {
        // Touch has no hover: the hold names the tool, in full (the grid shortens it).
        egui::Area::new(egui::Id::new((row, "name", tool.label())))
            .order(egui::Order::Tooltip)
            .fixed_pos(resp.rect.left_top() + vec2(-4.0, -40.0))
            .constrain(true)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(tl!(tool.label())).size(13.0).strong());
                });
            });
    }
    if ui.data(|d| d.get_temp::<Tool>(card_id)) == Some(tool) && subtools.len() > 1 {
        variant_card(app, ui, resp.rect, subtools, card_id);
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|d| d.remove::<Tool>(card_id));
    }
    resp.clicked() && !held
}

/// The variant card: every tool of a slot as a 36pt touch row above the button that opened
/// it. Both rows show this card, so a hold behaves the same in the bar and in the grid; the
/// rows carry the short names and take their width from the widest of them, so nothing
/// spills out of the phone.
fn variant_card(app: &mut NivetaApp, ui: &egui::Ui, anchor: Rect, subtools: &[Tool], card_id: egui::Id) {
    let t = Tokens::get(ui.ctx());
    let font = egui::FontId::proportional(12.5);
    let labels: Vec<&str> = subtools.iter().map(|&sub| Tool::short_display(tl!(sub.label()))).collect();
    let label_w = labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), t.text).size().x).fold(0.0f32, f32::max);
    let w = (label_w + 46.0).clamp(160.0, (ui.ctx().content_rect().width() - 16.0).max(140.0));
    let h = subtools.len() as f32 * 36.0 + (subtools.len().saturating_sub(1)) as f32 * 3.0 + 12.0;
    let area = egui::Area::new(card_id).order(egui::Order::Tooltip).fixed_pos(anchor.left_top() - vec2(0.0, h + 8.0)).constrain(true).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(6, 6)).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (&sub, label) in subtools.iter().zip(&labels) {
                    let is_sel = app.ui.tool == sub;
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
                    if is_sel {
                        ui.painter().rect_filled(r, t.radius_sm, t.accent_soft);
                        ui.painter().rect_stroke(r, t.radius_sm, egui::Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, t.radius_sm, t.hover);
                    }
                    let tint = if is_sel {
                        t.accent_text
                    } else if resp.hovered() {
                        t.text
                    } else {
                        t.icon
                    };
                    icons::paint(ui, Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(20.0, 20.0)), icons::tool_icon(sub), 18.0, tint);
                    let color = if is_sel { t.accent_text } else { t.text };
                    let mut job = egui::text::LayoutJob::simple_singleline((*label).to_owned(), font.clone(), color);
                    job.wrap = egui::text::TextWrapping::truncate_at_width((w - 42.0).max(1.0));
                    let g = ui.painter().layout_job(job);
                    ui.painter().galley(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, color);
                    if resp.clicked() {
                        app.ui.tool = sub;
                        ui.data_mut(|d| d.remove::<Tool>(card_id));
                    }
                }
            });
        });
    });
    ui.data_mut(|d| d.insert_temp(card_id.with("rect"), area.response.rect));
}

/// Favourite tools, touch-sized and scrollable, with the panel shortcuts beside them.
/// The active tool is always in the row (prepended when it is not a favourite), so the
/// selection never silently points at a tool the user cannot see. Hidden with no
/// document open: the start screen has no editing context.
pub fn tool_bar(app: &mut NivetaApp, ui: &mut egui::Ui) {
    if app.session.active().is_none() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    egui::Panel::bottom("mobile_tools")
        .exact_size(68.0)
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin { left: 8, right: 8, top: 5, bottom: 15 }))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tools_open = app.ui.mobile.tools_open;
                let tools_resp = icons::button_with_icon_size(ui, "toolbox", 48.0, 24.0, tools_open, "Tools");
                if tools_resp.clicked() {
                    app.ui.mobile.tools_open = !app.ui.mobile.tools_open;
                    if app.ui.mobile.tools_open {
                        app.ui.mobile.tools_filter.clear();
                    }
                }

                // Fixed buttons after the scrolled row: grid, three panel shortcuts.
                let rest = (ui.available_width() - 3.0 * 48.0 - 4.0).max(64.0);
                egui::ScrollArea::horizontal().id_salt("mobile-tools-scroll").auto_shrink([false, false]).max_width(rest).show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let mut favs = favourites().to_vec();
                        if !favs.contains(&app.ui.tool) {
                            let mut replaced = false;
                            for fav in favs.iter_mut() {
                                if crate::panels::tool_subtools(*fav).contains(&app.ui.tool) {
                                    *fav = app.ui.tool;
                                    replaced = true;
                                    break;
                                }
                            }
                            if !replaced {
                                favs.insert(0, app.ui.tool);
                            }
                        }
                        for tool in favs {
                            let tip = tl!(tool.label()).to_string();
                            let is_active_tool = app.ui.tool == tool;
                            let subtools = crate::panels::tool_subtools(tool);

                            // Exclusive blue accent border ONLY for the active editing tool
                            let resp = icons::button_with_icon_size(ui, icons::tool_icon(tool), 48.0, 24.0, is_active_tool, &tip);
                            if subtools.len() > 1 {
                                let c = resp.rect.right_bottom() - vec2(3.0, 3.0);
                                let triangle = [c - vec2(5.0, 0.0), c, c - vec2(0.0, 5.0)];
                                let tri_tint = if is_active_tool { t.accent_text } else { t.text_faint };
                                ui.painter().add(egui::Shape::convex_polygon(triangle.to_vec(), tri_tint, egui::Stroke::NONE));
                            }

                            if tool_press(app, ui, &resp, tool, subtools, FAV_ROW) {
                                app.ui.tool = tool;
                            }
                        }
                    });
                });
                for (icon, name, group) in [
                    ("palette", tl!("Color"), crate::dock::Group::Color),
                    ("sliders-horizontal", tl!("Properties"), crate::dock::Group::Properties),
                    ("layers", tl!("Layers"), crate::dock::Group::Layers),
                ] {
                    // Panel shortcuts use distinct filled style + bottom indicator dot (never tool blue selection border)
                    let on = app.ui.mobile.panel == Some(group);
                    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
                    if on {
                        ui.painter().rect_filled(rect, t.radius_sm, t.card);
                        ui.painter().circle_filled(pos2(rect.center().x, rect.bottom() - 5.0), 2.5, t.accent);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
                    }
                    let tint = if on || resp.hovered() { t.text } else { t.text_faint };
                    icons::paint(ui, rect, icon, 24.0, tint);
                    if resp.on_hover_text(name).clicked() {
                        app.ui.mobile.panel = if on { None } else { Some(group) };
                    }
                }
            });
        });
}

/// The tools a phone keeps one tap away; everything else is in the grid behind `toolbox`.
fn favourites() -> [Tool; 10] {
    use Tool::*;
    [Move, RectMarquee, Lasso, Brush, Eraser, Gradient, CloneStamp, Type, Hand, Zoom]
}

/// The full tool list over the canvas: high-density 3-4 column grid with subtools grouped
/// by slot, fluid vertical scrolling, and search fixed at the top.
pub fn tool_sheet(app: &mut NivetaApp, ctx: &egui::Context) {
    if !app.ui.mobile.tools_open || app.session.active().is_none() {
        return;
    }
    let screen = ctx.content_rect();
    let list_w = (screen.width() - 48.0).clamp(280.0, 420.0);
    let cols = if list_w >= 340.0 { 4 } else { 3 };
    let gap = 6.0;
    let card_w = ((list_w - 32.0 - (cols as f32 - 1.0) * gap) / cols as f32).clamp(48.0, 160.0);
    egui::Window::new(tl!("Tools"))
        .id(egui::Id::new("mobile-tools"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -84.0))
        .collapsible(false)
        .resizable(false)
        .constrain(true)
        .title_bar(false)
        .show(ctx, |ui| {
            let t = Tokens::get(ui.ctx());
            ui.set_min_width(list_w);
            ui.set_max_width(list_w);
            // Custom header: title left, X on the same row right, centered on the same Y axis.
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 40.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new(tl!("Tools")).size(14.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close = icons::button(ui, "x", 40.0, false, tl!("Close"));
                        close.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tl!("Close")));
                        if close.clicked() {
                            app.ui.mobile.tools_open = false;
                        }
                    });
                },
            );
            ui.add_space(8.0);
            egui::Frame::NONE
                .fill(t.field)
                .stroke(egui::Stroke::new(1.0, t.field_border))
                .corner_radius(t.radius_sm)
                .inner_margin(egui::Margin { left: 10, right: 10, top: 4, bottom: 4 })
                .show(ui, |ui| {
                    let inner_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(inner_w, 32.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (icon_rect, icon_resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                            icons::paint(ui, icon_rect, "search", 16.0, t.text_faint);
                            let text_w = ui.available_width();
                            let te_resp = ui.add(
                                egui::TextEdit::singleline(&mut app.ui.mobile.tools_filter)
                                    .hint_text(tl!("Search commands, tools and panels…"))
                                    .frame(egui::Frame::NONE)
                                    .desired_width(text_w),
                            );
                            if icon_resp.clicked() {
                                te_resp.request_focus();
                            }
                        },
                    );
                });
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .id_salt("mobile-tools-list")
                .auto_shrink([false, false])
                .max_height((screen.height() * 0.55).clamp(220.0, 480.0))
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    let q = app.ui.mobile.tools_filter.trim().to_lowercase();
                    let sections = crate::panels::visible_sections(&app.session.prefs().toolbar.hidden);
                    if !q.is_empty() {
                        let tools: Vec<Tool> = sections
                            .iter()
                            .flat_map(|section| section.iter().flat_map(|(_, slot)| slot.iter().copied()))
                            .filter(|tool| tl!(tool.label()).to_lowercase().contains(&q))
                            .collect();
                        if tools.is_empty() {
                            ui.label(RichText::new(tl!("No matching commands")).color(Tokens::get(ui.ctx()).text_faint));
                            return;
                        }
                        egui::Grid::new("mobile-tools-grid").num_columns(cols).spacing([gap, gap]).show(ui, |ui| {
                            for (i, tool) in tools.iter().enumerate() {
                                tool_card(app, ui, *tool, card_w, crate::panels::tool_subtools(*tool));
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                            if !tools.len().is_multiple_of(cols) {
                                ui.end_row();
                            }
                        });
                    } else {
                        let slots: Vec<Vec<Tool>> = sections.iter().flat_map(|section| section.iter().map(|(_, slot)| slot.clone())).collect();
                        egui::Grid::new("mobile-tools-grid").num_columns(cols).spacing([gap, gap]).show(ui, |ui| {
                            for (i, slot) in slots.iter().enumerate() {
                                let active_in_slot = slot.iter().find(|&&t| t == app.ui.tool).copied();
                                let display_tool = active_in_slot.unwrap_or(slot[0]);
                                tool_card(app, ui, display_tool, card_w, slot);
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                            if !slots.len().is_multiple_of(cols) {
                                ui.end_row();
                            }
                        });
                    }
                    ui.add_space(12.0);
                });
        });
}

/// A card's name, wrapped onto at most two rows and centred inside the card, plus the point
/// to paint it at. `halign = Center` centres every row on the galley's origin, so that point
/// is the card's centre line (not a top-left corner).
fn card_label(ctx: &egui::Context, card: Rect, text: &str, color: egui::Color32) -> (std::sync::Arc<egui::Galley>, egui::Pos2) {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), egui::FontId::proportional(11.0), color, (card.width() - 6.0).max(1.0));
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    (ctx.fonts_mut(|f| f.layout_job(job)), pos2(card.center().x, card.top() + 34.0))
}

/// One compact touch card: 20px icon over the short name, which wraps onto a second row
/// instead of ellipsing at once (the hold card lists the slot's variants).
fn tool_card(app: &mut NivetaApp, ui: &mut egui::Ui, tool: Tool, w: f32, subtools: &[Tool]) {
    let t = Tokens::get(ui.ctx());
    let full = tl!(tool.label()).to_string();
    let short = Tool::short_display(tl!(tool.label())).to_string();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, full.clone()));
    let is_sel = app.ui.tool == tool;
    let tint = icons::button_chrome(ui, r, is_sel, resp.hovered());
    icons::paint(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 18.0), vec2(24.0, 24.0)), icons::tool_icon(tool), 20.0, tint);
    if subtools.len() > 1 {
        let c = r.right_bottom() - vec2(3.0, 3.0);
        let triangle = [c - vec2(4.0, 0.0), c, c - vec2(0.0, 4.0)];
        let tri_tint = if is_sel { t.accent_text } else { t.text_faint };
        ui.painter().add(egui::Shape::convex_polygon(triangle.to_vec(), tri_tint, egui::Stroke::NONE));
    }
    let fg = if is_sel { t.accent_text } else { t.text };
    let (label, at) = card_label(ui.ctx(), r, &short, fg);
    ui.painter().galley(at, label, fg);
    let resp = resp.on_hover_text(full);
    if tool_press(app, ui, &resp, tool, subtools, GRID_ROW) {
        app.ui.tool = tool;
        app.ui.mobile.tools_open = false;
        app.ui.mobile.tools_filter.clear();
    }
}

/// The bottom sheet: one dock group at a time, with its own height cap and scrolling, so
/// the canvas takes the room back as soon as it closes. The bodies are the desktop dock's
/// ([`crate::panels::dock_body`]), sharing its state and commands.
pub fn sheet(app: &mut NivetaApp, ui: &mut egui::Ui) {
    if app.session.active().is_none() {
        return;
    }
    let Some(group) = app.ui.mobile.panel else { return };
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let h = (screen.height() * 0.45).clamp(260.0, 420.0);
    let t = Tokens::get(ui.ctx());
    egui::Panel::bottom("mobile_sheet")
        .exact_size(h)
        .frame(egui::Frame::NONE.fill(t.dock).inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 6 }))
        .show(ui, |outer| {
            let body = outer.max_rect();
            let clip = outer.clip_rect();
            let mut inner = outer.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
            inner.set_clip_rect(Rect::from_min_max(pos2(clip.min.x, body.min.y.max(clip.min.y)), pos2(clip.max.x, body.max.y.min(clip.max.y))));
            let ui = &mut inner;

            let pro = Tokens::get(ui.ctx()).pro;
            let tabs = group.tabs(pro);
            let has_subtabs = tabs.len() > 1;

            // Unified 40pt header row: horizontally scrolling group pills with safety margin,
            // compact dropdown selector for subtabs, and fixed Close button on the right.
            let row_w = ui.available_width();
            ui.allocate_ui_with_layout(vec2(row_w, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut groups = vec![
                    (crate::dock::Group::Color, tl!("Color")),
                    (crate::dock::Group::Properties, tl!("Properties")),
                    (crate::dock::Group::Layers, tl!("Layers")),
                    (crate::dock::Group::History, tl!("History")),
                    (crate::dock::Group::Navigator, tl!("Navigator")),
                ];
                if app.ui.panels.character {
                    groups.push((crate::dock::Group::Character, tl!("Character")));
                }
                let right_reserve = 32.0 + if has_subtabs { 100.0 } else { 0.0 } + 16.0;
                let rest = (row_w - right_reserve).max(64.0);
                egui::ScrollArea::horizontal()
                    .id_salt("mobile-sheet-groups")
                    .auto_shrink([true, true])
                    .max_width(rest)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (g, label) in groups {
                                if widgets::pill_tab(ui, label, group == g).clicked() {
                                    app.ui.mobile.panel = if group == g { None } else { Some(g) };
                                }
                            }
                            ui.add_space(8.0);
                        });
                    });

                if has_subtabs {
                    let mut sel = tab_index(&app.ui.dock_tabs, group).min(tabs.len().saturating_sub(1));
                    let opts: Vec<(usize, &str)> = tabs.iter().enumerate().map(|(i, &tab_name)| (i, tl!(tab_name))).collect();
                    // Long tab names (Layer Comps in most languages) must not widen the row past Close.
                    let picked = ui.scope(|ui| {
                        ui.set_max_width(92.0);
                        widgets::dropdown(ui, "mobile-sheet-subtab", &mut sel, &opts, 92.0)
                    });
                    if picked.inner {
                        *tab_index_mut(&mut app.ui.dock_tabs, group) = sel;
                    }
                }

                if icons::button(ui, "x", 32.0, false, tl!("Close")).clicked() {
                    app.ui.mobile.panel = None;
                }
            });

            let tab = tab_index(&app.ui.dock_tabs, group).min(tabs.len().saturating_sub(1));
            if group.scrolls_itself(tab) {
                crate::panels::dock_body(app, ui, group, tab);
            } else {
                egui::ScrollArea::vertical().id_salt(("mobile-sheet", group.key())).auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space(8.0);
                    crate::panels::dock_body(app, ui, group, tab);
                    ui.add_space(8.0);
                });
            }
            outer.expand_to_include_rect(body);
        });
}

fn tab_index(tabs: &crate::state::DockTabs, group: crate::dock::Group) -> usize {
    match group {
        crate::dock::Group::Color => tabs.color,
        crate::dock::Group::Properties => tabs.properties,
        crate::dock::Group::Character => tabs.character,
        crate::dock::Group::Navigator => tabs.navigator,
        crate::dock::Group::History => tabs.history,
        crate::dock::Group::Layers => tabs.layers,
    }
}

fn tab_index_mut(tabs: &mut crate::state::DockTabs, group: crate::dock::Group) -> &mut usize {
    match group {
        crate::dock::Group::Color => &mut tabs.color,
        crate::dock::Group::Properties => &mut tabs.properties,
        crate::dock::Group::Character => &mut tabs.character,
        crate::dock::Group::Navigator => &mut tabs.navigator,
        crate::dock::Group::History => &mut tabs.history,
        crate::dock::Group::Layers => &mut tabs.layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use serde_json::json;

    fn app() -> NivetaApp {
        NivetaApp::new(niveta_engine::Session::new(), crate::Services::default())
    }

    /// One frame of the bottom bar driven by raw pointer events: a tap and a hold differ
    /// only in the timing between the press and the release. (The kittest drag/drop helpers
    /// drop the cursor on release, which makes egui see no click at all.)
    fn bar_frame(app: &mut NivetaApp, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
        let mut out = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                events,
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 800.0))),
                ..Default::default()
            },
            |ui| tool_bar(app, ui),
        );
        out.textures_delta.clear();
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// The clickable rects of one size the last pass laid out, top to bottom then left to
    /// right: how the tests find the bar's buttons and the card's rows.
    fn clickable(ctx: &egui::Context, size: egui::Vec2) -> Vec<Rect> {
        let mut rects: Vec<Rect> = ctx.viewport(|v| {
            v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.rect.size() == size && w.sense.senses_click()).map(|w| w.rect).collect()
        });
        rects.sort_by(|a, b| a.top().total_cmp(&b.top()).then(a.left().total_cmp(&b.left())));
        rects
    }

    /// A phone with a document open and two settled frames of bottom bar behind it.
    fn bar(app: &mut NivetaApp) -> egui::Context {
        app.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        let ctx = egui::Context::default();
        NivetaApp::setup_context(&ctx, crate::theme::ThemeKind::Pro);
        bar_frame(app, &ctx, 0.0, vec![]);
        bar_frame(app, &ctx, 0.1, vec![]);
        ctx
    }

    /// The open card's rows are found by count (their widget rects are layer-local) and
    /// aimed at through the card's own area rect.
    fn card_row_count(ctx: &egui::Context) -> usize {
        clickable(ctx, vec2(160.0, 36.0)).len()
    }

    /// A row of the open card: 6pt margin, then 36pt rows 3pt apart.
    fn card_row(ctx: &egui::Context, index: usize) -> egui::Pos2 {
        let card = ctx.memory(|m| m.area_rect(card_id())).expect("the card is up");
        pos2(card.left() + 46.0, card.top() + 6.0 + 39.0 * index as f32 + 18.0)
    }

    /// A bottom-bar favourite by index (0 = Move, 2 = Lasso, 3 = Brush…): the row starts
    /// after the tools button (8 + 48 + 4), each button is 48 wide with 4 between. Only the
    /// first few are on screen without scrolling, so the tests hold those.
    fn fav_button(ctx: &egui::Context, index: f32) -> egui::Pos2 {
        let at = pos2(8.0 + 48.0 + 4.0 + 52.0 * index + 24.0, 761.0);
        let rect = clickable(ctx, vec2(48.0, 48.0)).into_iter().find(|r| r.contains(at)).unwrap_or_else(|| panic!("the bar drew favourite {index}"));
        assert!(rect.max.x <= 360.0, "favourite {index} is on screen: {rect:?}");
        rect.center()
    }

    fn card_id() -> egui::Id {
        egui::Id::new((FAV_ROW, "card"))
    }

    /// A tap on a bar tool selects it and never opens the variant card: tapping the active
    /// tool (the one with subtools) used to toggle the card open.
    #[test]
    fn bar_tap_selects_and_never_opens_the_variant_card() {
        let mut a = app();
        let ctx = bar(&mut a);
        let lasso = fav_button(&ctx, 2.0);
        for active in [Tool::Move, Tool::Lasso] {
            a.ui.tool = active;
            bar_frame(&mut a, &ctx, 1.0, vec![egui::Event::PointerMoved(lasso), pointer(lasso, true)]);
            bar_frame(&mut a, &ctx, 1.05, vec![pointer(lasso, false)]);
            bar_frame(&mut a, &ctx, 1.1, vec![]);
            assert_eq!(a.ui.tool, Tool::Lasso, "{active:?}: the tap selects the tool");
            assert!(ctx.data(|d| d.get_temp::<Tool>(card_id())).is_none(), "{active:?}: a tap never opens the card");
            assert_eq!(card_row_count(&ctx), 0, "{active:?}: no variant rows after a tap");
        }
    }

    /// Holding a bar tool opens its variant card above the bar: the release that ends the
    /// hold selects nothing, and a row picks the variant.
    #[test]
    fn bar_hold_opens_the_variant_card() {
        let mut a = app();
        let ctx = bar(&mut a);
        a.ui.tool = Tool::Lasso;
        let lasso = fav_button(&ctx, 2.0);
        bar_frame(&mut a, &ctx, 1.0, vec![egui::Event::PointerMoved(lasso), pointer(lasso, true)]);
        bar_frame(&mut a, &ctx, 1.36, vec![]);
        assert_eq!(ctx.data(|d| d.get_temp::<Tool>(card_id())), Some(Tool::Lasso), "the hold opens the card");
        assert_eq!(card_row_count(&ctx), crate::panels::tool_subtools(Tool::Lasso).len(), "every variant gets a row");
        bar_frame(&mut a, &ctx, 1.4, vec![pointer(lasso, false)]);
        bar_frame(&mut a, &ctx, 1.45, vec![]);
        assert_eq!(a.ui.tool, Tool::Lasso, "the release that ends a hold selects nothing");
        assert_eq!(ctx.data(|d| d.get_temp::<Tool>(card_id())), Some(Tool::Lasso), "the card stays up for the tap");
        // The third row is the Magnetic Lasso (Lasso, Polygonal Lasso, Magnetic Lasso).
        let row = card_row(&ctx, 2);
        bar_frame(&mut a, &ctx, 2.0, vec![egui::Event::PointerMoved(row), pointer(row, true)]);
        bar_frame(&mut a, &ctx, 2.05, vec![pointer(row, false)]);
        assert_eq!(a.ui.tool, Tool::MagneticLasso, "the row picks the variant");
        assert!(ctx.data(|d| d.get_temp::<Tool>(card_id())).is_none(), "picking one closes the card");
    }

    /// A press anywhere off the card dismisses it (touch's click-outside), so a stale card
    /// never survives the next gesture.
    #[test]
    fn bar_press_away_dismisses_the_variant_card() {
        let mut a = app();
        let ctx = bar(&mut a);
        a.ui.tool = Tool::Lasso;
        let lasso = fav_button(&ctx, 2.0);
        bar_frame(&mut a, &ctx, 1.0, vec![egui::Event::PointerMoved(lasso), pointer(lasso, true)]);
        bar_frame(&mut a, &ctx, 1.36, vec![]);
        assert_eq!(ctx.data(|d| d.get_temp::<Tool>(card_id())), Some(Tool::Lasso), "the hold opens the card");
        let grid = clickable(&ctx, vec2(48.0, 48.0))[0].center();
        bar_frame(&mut a, &ctx, 1.6, vec![pointer(lasso, false)]);
        bar_frame(&mut a, &ctx, 1.7, vec![egui::Event::PointerMoved(grid), pointer(grid, true)]);
        assert!(ctx.data(|d| d.get_temp::<Tool>(card_id())).is_none(), "pressing away dismisses the card");
        bar_frame(&mut a, &ctx, 1.75, vec![pointer(grid, false)]);
    }

    /// The tool grid's cards behave like the bar's buttons: holding one opens the same
    /// variant card, and the release that ends the hold still selects nothing.
    #[test]
    fn tool_sheet_hold_opens_the_variant_card() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.tools_open = true;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                tool_sheet(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let tool = h.state().ui.tool;
        let brush = h.query_all_by_label("Brush Tool").next().expect("the grid shows the brush").rect().center();
        h.drag_at(brush);
        h.run_steps(3);
        let card = egui::Id::new((GRID_ROW, "card"));
        assert_eq!(h.ctx.data(|d| d.get_temp::<Tool>(card)), Some(Tool::Brush), "the hold opens the grid's card");
        h.drop_at(brush);
        h.run_steps(2);
        assert_eq!(h.state().ui.tool, tool, "the release that ends a hold selects nothing");
        assert!(h.state().ui.mobile.tools_open, "the sheet stays up for the variant");
    }

    #[test]
    fn narrow_screens_use_the_mobile_chrome() {
        let ctx = egui::Context::default();
        for (w, h, mobile) in
            [(360.0, 800.0, true), (390.0, 844.0, true), (412.0, 915.0, true), (800.0, 600.0, false), (1024.0, 768.0, false), (1440.0, 900.0, false)]
        {
            let mut out =
                ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))), ..Default::default() }, |_| {});
            out.textures_delta.clear();
            assert_eq!(is_mobile(&ctx), mobile, "{w}x{h}");
        }
    }

    #[test]
    fn mobile_state_serializes_with_the_rest() {
        let mut s = crate::state::UiState::default();
        assert_eq!(s.mobile.panel, None);
        s.mobile.panel = Some(crate::dock::Group::Layers);
        s.mobile.tools_open = true;
        let back: crate::state::UiState = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back.mobile.panel, Some(crate::dock::Group::Layers));
        assert!(back.mobile.tools_open);
    }

    /// The mobile chrome renders at phone widths and leaves the canvas room: at 360 pt
    /// the canvas keeps the full width (no desktop side panels) with the sheet closed, and
    /// stays usable with the sheet open.
    #[test]
    fn chrome_renders_at_360_points() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 200, "height": 200})).unwrap();
        let chrome = |ui: &mut egui::Ui, app: &mut NivetaApp| {
            // The themed fonts install after the first frame; skip until they are in.
            if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                return;
            }
            let ctx = ui.ctx().clone();
            header(app, ui);
            options_strip(app, ui);
            tool_bar(app, ui);
            sheet(app, ui);
            tool_sheet(app, &ctx);
            crate::canvas::document_area(app, ui);
        };
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(chrome, a);
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
        h.run_steps(60);
        assert!(is_mobile(&h.ctx));
        let r = h.state().last_canvas_rect;
        assert!(r.width() >= 340.0, "full width with no side panels: {r:?}");
        assert!(r.height() > 500.0, "canvas dominates with the sheet closed: {r:?}");
        // Open the sheet and the tool grid: everything still renders, canvas stays usable.
        h.state_mut().ui.mobile.panel = Some(crate::dock::Group::Layers);
        h.state_mut().ui.mobile.tools_open = true;
        h.run_steps(6);
        assert!(h.query_all_by_label("Export").next().is_some(), "the header keeps Export visible");
        assert!(h.query_all_by_label("Tools").next().is_some(), "the tool grid opens");
        assert_eq!(h.state().ui.mobile.panel, Some(crate::dock::Group::Layers));
        let r = h.state().last_canvas_rect;
        assert!(r.width() >= 340.0, "the sheet never squeezes the width: {r:?}");
        assert!(r.height() > 200.0, "the canvas stays usable with the sheet open: {r:?}");
    }

    /// The sheet body renders inside the window: the group and sub-tab rows take
    /// one row each, so the panel body keeps the rest of the sheet. (Both rows
    /// used `horizontal_centered`, which allocates the whole sheet height and
    /// pushed the body off-screen, leaving every tab empty.)
    #[test]
    fn sheet_body_stays_inside_the_window() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 200, "height": 200})).unwrap();
        a.ui.mobile.panel = Some(crate::dock::Group::Layers);
        let chrome = |ui: &mut egui::Ui, app: &mut NivetaApp| {
            if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                return;
            }
            let ctx = ui.ctx().clone();
            header(app, ui);
            options_strip(app, ui);
            tool_bar(app, ui);
            sheet(app, ui);
            tool_sheet(app, &ctx);
            crate::canvas::document_area(app, ui);
        };
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(chrome, a);
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        for probe in ["Opacity", "Background"] {
            let n = h.query_all_by_label_contains(probe).next().unwrap_or_else(|| panic!("the layers body renders {probe}"));
            assert!(n.rect().max.y <= 800.0, "{probe} is inside the window: {:?}", n.rect());
        }
    }

    /// Opening and closing the sheet never touches the editing state.
    #[test]
    fn sheet_keeps_the_edit_state() {
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.tool = Tool::Brush;
        let rev = a.session.active().unwrap().revision;
        let journal = a.session.journal.len();
        for panel in [crate::dock::Group::Color, crate::dock::Group::Properties, crate::dock::Group::Layers] {
            a.ui.mobile.panel = Some(panel);
            let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
                |ui, app: &mut NivetaApp| {
                    if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                        return;
                    }
                    sheet(app, ui);
                },
                a,
            );
            NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
            h.run_steps(3);
            a = h.into_state();
            a.ui.mobile.panel = None;
            assert_eq!(a.ui.tool, Tool::Brush, "the tool survives {panel:?}");
            assert_eq!(a.session.active().unwrap().revision, rev, "the document survives {panel:?}");
            assert_eq!(a.session.journal.len(), journal, "no command ran for {panel:?}");
        }
    }

    /// The home screen carries no promo at any width: no Discord, no links.
    #[test]
    fn start_screen_has_no_promo_on_phones() {
        use egui_kittest::kittest::Queryable;
        for w in [360.0, 1440.0] {
            let a = app();
            assert!(a.session.documents().is_empty());
            let mut h = Harness::builder().with_size(vec2(w, 800.0)).build_ui_state(
                |ui, app: &mut NivetaApp| {
                    if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                        return;
                    }
                    crate::canvas::document_area(app, ui);
                },
                a,
            );
            NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
            h.run_steps(6);
            assert!(h.query_all_by_label_contains("Discord").next().is_none(), "{w} pt promo");
            assert!(h.query_all_by_label_contains("GitHub").next().is_none(), "{w} pt links");
            assert!(h.query_all_by_label_contains("Your creations").next().is_some(), "{w} pt home");
        }
    }

    /// The tool sheet names every tool: touch has no hover, so the old icon-only grid
    /// left 52 tools undescribed. Each row carries its tool label as its accessible name.
    #[test]
    fn tool_sheet_names_every_tool() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.tool = Tool::Brush;
        a.ui.mobile.tools_open = true;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                tool_sheet(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        for probe in ["Brush Tool", "Clone Stamp Tool", "Horizontal Type Tool", "Zoom Tool"] {
            assert!(h.query_all_by_label_contains(probe).next().is_some(), "the sheet names {probe}");
        }
    }

    /// Card names never leave their card: every tool, in every UI language, wraps onto at
    /// most two rows inside the narrowest card the sheet makes (320pt screen, three columns),
    /// and the paint point centres those rows (`halign = Center` puts the origin in the middle).
    #[test]
    fn tool_card_names_stay_inside_the_card() {
        let ctx = egui::Context::default();
        NivetaApp::setup_context(&ctx, crate::theme::ThemeKind::Pro);
        // The themed fonts install on the first frame.
        let mut out =
            ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 800.0))), ..Default::default() }, |_| {});
        out.textures_delta.clear();
        let card = egui::Rect::from_min_size(egui::pos2(24.0, 400.0), vec2(78.7, 64.0));
        let tools: Vec<Tool> = crate::panels::visible_sections(&[]).into_iter().flatten().flat_map(|(_, slot)| slot).collect();
        assert!(tools.len() > 30, "the sweep covers the whole toolbox");
        for lang in crate::i18n::Lang::all() {
            crate::i18n::set_current(lang);
            for tool in &tools {
                let short = Tool::short_display(crate::i18n::t(tool.label()));
                let (g, at) = card_label(&ctx, card, short, egui::Color32::WHITE);
                let painted = g.rect.translate(at.to_vec2());
                assert!(card.contains_rect(painted.expand(0.5)), "{}: {short:?} leaves its card: {painted:?}", lang.code());
            }
        }
        crate::i18n::set_current(crate::i18n::Lang::EN);
    }

    /// The sheet filter narrows the rows ("heal" keeps the healing tools, drops the brush).
    #[test]
    fn tool_sheet_filter_narrows_the_rows() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.tools_open = true;
        a.ui.mobile.tools_filter = "heal".into();
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                tool_sheet(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        assert!(h.query_all_by_label_contains("Healing Brush Tool").next().is_some(), "the filter keeps matches");
        assert!(h.query_all_by_label("Brush Tool").next().is_none(), "the filter drops the rest");
        assert!(h.query_all_by_label_contains("No matching commands").next().is_none(), "matches exist, so no empty state");
    }

    /// The tool window stays on screen: a bare right-to-left close row once measured
    /// screen height and blew the window off the top (only its bottom showed on-device).
    #[test]
    fn tool_sheet_stays_inside_the_window() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.tools_open = true;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                tool_sheet(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let win = h.query_all_by_label_contains("Tools").next().expect("the tool window renders").rect();
        assert!(win.min.y >= 0.0 && win.max.y <= 800.0 && win.max.x <= 360.0, "the window stays on screen: {win:?}");
        for probe in ["Move Tool", "Rectangular Marquee Tool"] {
            let n = h.query_all_by_label_contains(probe).next().unwrap_or_else(|| panic!("the first row shows {probe}"));
            assert!(n.rect().min.y >= 0.0 && n.rect().max.y <= 800.0, "{probe} is inside the window: {:?}", n.rect());
        }
    }

    #[test]
    fn tool_sheet_header_is_vertically_centered() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.tools_open = true;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                tool_sheet(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let title = h.query_all_by_label("Tools").find(|w| w.rect().height() < 50.0).expect("the Tools label is present").rect();
        let close = h.query_all_by_label("Close").next().expect("the Close button is present").rect();
        assert!((title.center().y - close.center().y).abs() <= 1.5, "title and close button are vertically centered: title {title:?}, close {close:?}");
    }

    #[test]
    fn bar_toolbox_button_aligns_with_tool_buttons_and_toggles() {
        let mut a = app();
        let ctx = bar(&mut a);
        let buttons = clickable(&ctx, vec2(48.0, 48.0));
        assert!(buttons.len() >= 2, "bar renders toolbox and tool buttons");
        let toolbox = buttons[0];
        let first_tool = buttons[1];
        assert_eq!(toolbox.min.x, 8.0, "toolbox button respects left margin");
        assert_eq!(toolbox.size(), vec2(48.0, 48.0), "toolbox button has standard 48x48 size");
        assert!((toolbox.center().y - first_tool.center().y).abs() <= 0.5, "toolbox button is vertically aligned with tool buttons");

        // Tapping the toolbox button opens the tool sheet.
        assert!(!a.ui.mobile.tools_open);
        let center = toolbox.center();
        bar_frame(&mut a, &ctx, 1.0, vec![egui::Event::PointerMoved(center), pointer(center, true)]);
        bar_frame(&mut a, &ctx, 1.05, vec![pointer(center, false)]);
        bar_frame(&mut a, &ctx, 1.1, vec![]);
        assert!(a.ui.mobile.tools_open, "tapping the toolbox button opens tools");
    }

    /// The Adjustments tab starts at the top of the sheet: unshrunk horizontal pill
    /// scrolls once ate the panel height and pushed the body out under the canvas.
    #[test]
    fn sheet_adjustments_stay_inside_the_window() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.panel = Some(crate::dock::Group::Properties);
        a.ui.dock_tabs.properties = 1;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                tool_bar(app, ui);
                sheet(app, ui);
                crate::canvas::document_area(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        for probe in ["Add an adjustment", "Brightness/Contrast", "Levels"] {
            let n = h.query_all_by_label_contains(probe).next().unwrap_or_else(|| panic!("the adjustments body renders {probe}"));
            assert!(n.rect().min.y >= 0.0 && n.rect().max.y <= 800.0, "{probe} is inside the window: {:?}", n.rect());
        }
    }

    /// The layer comps tab keeps the sheet header on screen: its long name once widened the
    /// subtab dropdown past the close button and off the phone.
    #[test]
    fn sheet_layer_comps_subtab_stays_inside_the_window() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.panel = Some(crate::dock::Group::History);
        a.ui.dock_tabs.history = 2;
        let mut h = Harness::builder().with_size(vec2(320.0, 700.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                tool_bar(app, ui);
                sheet(app, ui);
                crate::canvas::document_area(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        // "Composição de camadas" is long enough to widen the row; the harness does not sync prefs itself.
        crate::i18n::set_current(crate::i18n::Lang::from_code("pt-br").expect("pt-br"));
        h.run_steps(2);
        let combo = h.query_all_by_role(egui::accesskit::Role::ComboBox).next().expect("the subtab dropdown renders").rect();
        assert!(combo.min.x >= 0.0 && combo.max.x <= 320.0 - 32.0 - 4.0, "the subtab keeps room for Close: {combo:?}");
    }

    /// The Layers footer stays inside the sheet: the 56pt touch cells once overflowed
    /// the 30pt desktop footer bar onto the bottom nav, and its right-to-left bar hid
    /// buttons off the left edge.
    #[test]
    fn sheet_layers_footer_stays_inside_the_window() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.panel = Some(crate::dock::Group::Layers);
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                tool_bar(app, ui);
                sheet(app, ui);
                crate::canvas::document_area(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let del = h.query_all_by_label_contains("Delete layer").next().expect("the footer renders Delete").rect();
        assert!(del.max.y <= 800.0, "Delete stays above the bottom nav: {del:?}");
        let link = h.query_all_by_label_contains("Link layers").next().expect("the footer renders Link").rect();
        assert!(link.min.x >= 0.0 && link.max.y <= 800.0, "Link starts on screen: {link:?}");
    }

    /// The Layers footer's New cell opens a menu instead of making a layer on the
    /// spot: a plain layer, or a picture imported as one (a phone had no way to do
    /// the latter; without a picker the on-device browser picks the picture).
    #[test]
    fn layers_footer_new_cell_offers_a_layer_or_an_imported_picture() {
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.mobile.panel = Some(crate::dock::Group::Layers);
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                tool_bar(app, ui);
                sheet(app, ui);
                crate::canvas::document_area(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        // The cell is named after its tip (the layer drop target keeps that name).
        let new_cell = h.get_by_label("Create a new layer").rect().center();
        let tap = |h: &mut Harness<'_, NivetaApp>, at: egui::Pos2| {
            h.drag_at(at);
            h.run_steps(1);
            h.drop_at(at);
            h.run_steps(3);
        };
        tap(&mut h, new_cell);
        let plain_node = h.get_by_label("New Layer");
        assert!(plain_node.rect().max.y <= new_cell.y, "the floating card opens upwards above the footer");
        let plain = plain_node.rect().center();
        tap(&mut h, plain);
        assert_eq!(h.state().session.journal.last().map(|(id, _)| id.as_str()), Some("layer.new.layer"));
        // The menu closed with its item: open it again for the import.
        let new_cell = h.get_by_label("Create a new layer").rect().center();
        tap(&mut h, new_cell);
        let import = h.get_by_label("Import picture as layer").rect().center();
        tap(&mut h, import);
        assert!(h.state().ui.device_browser.is_some(), "no picker service: the phone browser picks the picture");
    }

    /// The options strip hides the active tool's name (the bottom bar already marks it)
    /// but keeps its contextual controls.
    #[test]
    fn options_strip_hides_the_tool_name_but_keeps_its_options() {
        use egui_kittest::kittest::Queryable;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.ui.tool = Tool::CloneStamp;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                options_strip(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(6);
        assert!(h.query_all_by_label_contains("Clone Stamp Tool").next().is_none(), "the strip no longer repeats the active tool");
        assert!(h.query_all_by_label_contains("Aligned").next().is_some(), "the Clone Stamp options stay");
        assert!(h.query_all_by_label_contains("Set Source").next().is_some(), "the touch Set Source toggle is there");
    }

    /// With no document open the strip draws nothing: there is no tool context.
    #[test]
    fn options_strip_hides_without_a_document() {
        use egui_kittest::kittest::Queryable;
        let a = app();
        assert!(a.session.active().is_none());
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                options_strip(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(6);
        assert!(h.query_all_by_label_contains("Aligned").next().is_none(), "no tool options without a document");
    }

    /// The canvas never covers the sheet: at the phone's density (ppp 2.57) the Layers
    /// body ran a few points past the sheet's exact height, the bottom panel then reported
    /// its top that much lower, and the canvas painted over the group pills (SM-S928B).
    #[test]
    fn canvas_stays_above_the_sheet_at_phone_density() {
        for (w, hh, ppp) in [(360.0, 800.0, 1.0), (420.0, 910.0, 2.56875), (412.0, 915.0, 2.625), (360.0, 640.0, 3.0)] {
            let mut a = app();
            a.run("file.new", json!({"width": 200, "height": 200})).unwrap();
            for _ in 0..7 {
                a.run("layer.new.layer", json!({})).unwrap();
            }
            a.ui.mobile.panel = Some(crate::dock::Group::Layers);
            let chrome = |ui: &mut egui::Ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                options_strip(app, ui);
                tool_bar(app, ui);
                sheet(app, ui);
                crate::canvas::document_area(app, ui);
            };
            let mut h = Harness::builder().with_size(vec2(w, hh)).with_pixels_per_point(ppp).build_ui_state(chrome, a);
            NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
            h.run_steps(8);
            let sheet_top = hh - 68.0 - (hh * 0.45_f32).clamp(260.0, 420.0);
            let canvas = h.state().last_canvas_rect;
            assert!(canvas.max.y <= sheet_top + 0.5, "{w}x{hh}@{ppp}: canvas {canvas:?} runs into the sheet at {sheet_top}");
        }
    }

    /// Two fingers over the canvas count as navigation, one (or none) does not.
    #[test]
    fn two_fingers_navigate_single_touch_paints() {
        use egui::{Event, TouchDeviceId, TouchId, TouchPhase};
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 600.0));
        let ctx = egui::Context::default();
        let dev = TouchDeviceId(7);
        let touch = |id: u64, phase: TouchPhase, pos: egui::Pos2| Event::Touch { device_id: dev, id: TouchId(id), phase, pos, force: None };
        let c = rect.center();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 800.0));
        let frame = |time: f64, events: Vec<Event>| {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() }, |_| {});
            out.textures_delta.clear();
        };
        // Hover first: a gesture needs a pointer position to start from.
        frame(1.0, vec![Event::PointerMoved(c)]);
        assert_eq!(two_finger(&ctx, rect), None);
        // One finger: still a painting touch, not navigation.
        frame(2.0, vec![touch(1, TouchPhase::Start, c)]);
        assert_eq!(two_finger(&ctx, rect), None, "one finger paints");
        // A second finger lands: from now on the gesture navigates.
        frame(3.0, vec![touch(2, TouchPhase::Start, c + vec2(40.0, 0.0))]);
        let m = two_finger(&ctx, rect).expect("two fingers navigate");
        assert!(m.num_touches >= 2);
        // Outside the canvas (over the tool bar) it is not a canvas gesture.
        let bar = egui::Rect::from_min_size(egui::pos2(0.0, 740.0), vec2(360.0, 60.0));
        assert_eq!(two_finger(&ctx, bar), None);
    }

    /// The strip's controls sit on the strip's centre line (the header's 26, plus the header's
    /// 52): the strip's scroll area used to hold a plain `horizontal` row, which sized itself to
    /// its content and pinned the controls to the strip's top edge, chip-first.
    #[test]
    fn options_strip_centers_its_controls() {
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        let ctx = egui::Context::default();
        NivetaApp::setup_context(&ctx, crate::theme::ThemeKind::Pro);
        top_bar_frame(&mut a, &ctx); // fonts and panel state settle on the second frame
        top_bar_frame(&mut a, &ctx);
        let mut controls = 0;
        ctx.viewport(|v| {
            for w in v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()) {
                let r = w.rect;
                let (cy, h) = (r.center().y, r.height());
                // Widgets drawn inside the strip's band, tall enough to be a control.
                if !(54.0..98.0).contains(&cy) || !(12.0..=48.0).contains(&h) {
                    continue;
                }
                assert!((cy - 76.0).abs() <= 1.5, "strip control {r:?} sits off the strip's centre");
                controls += 1;
            }
        });
        assert!(controls >= 5, "the strip draws its tool options, got {controls}");
    }

    /// One frame of the mobile top bar (header + options strip), with the painted shapes.
    fn top_bar_frame(app: &mut NivetaApp, ctx: &egui::Context) -> Vec<egui::epaint::ClippedShape> {
        let out = ctx.run_ui(
            egui::RawInput { time: Some(0.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 800.0))), ..Default::default() },
            |ui| {
                header(app, ui);
                options_strip(app, ui);
            },
        );
        let egui::FullOutput { mut textures_delta, shapes, .. } = out;
        textures_delta.clear();
        shapes
    }

    /// The top bar carries two separator lines: one under the header separating it from the
    /// options strip, and one at the bottom of the options strip separating it from the canvas.
    #[test]
    fn mobile_top_bar_paints_separator_lines() {
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        let ctx = egui::Context::default();
        NivetaApp::setup_context(&ctx, crate::theme::ThemeKind::Pro);
        top_bar_frame(&mut a, &ctx); // fonts and panel state settle on the second frame
        let separator = Tokens::get(&ctx).separator;
        let lines: Vec<f32> = top_bar_frame(&mut a, &ctx)
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::LineSegment { points: [p, q], stroke } if stroke.color == separator && (p.y - q.y).abs() < 0.5 => Some(p.y),
                _ => None,
            })
            .collect();
        // Header 52 + options strip 48: one line at ~52 and one at ~100.
        assert_eq!(lines.len(), 2, "separator lines for header and options strip, got {lines:?}");
        assert!((51.0..=53.0).contains(&lines[0]), "the line separates header and options strip, got {}", lines[0]);
        assert!((98.0..=100.5).contains(&lines[1]), "the line sits at the bottom of the options strip, got {}", lines[1]);
    }

    /// The header carries Home: tapping it parks the documents on the Home screen,
    /// tapping again comes back.
    #[test]
    fn header_home_button_toggles_the_home_screen() {
        use egui_kittest::Harness;
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        assert!(a.ui.chrome.home.is_none());
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                // The themed fonts install after the first frame; skip until they are in.
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
        h.run_steps(8);
        // Touch-sized house button at the header's left edge (margin 4 + half of 48).
        let at = egui::pos2(28.0, 26.0);
        h.drag_at(at);
        h.run_steps(1);
        h.drop_at(at);
        h.run_steps(2);
        assert_eq!(h.state().ui.chrome.home, Some(1), "tapping Home parks the document there");
        h.drag_at(at);
        h.run_steps(1);
        h.drop_at(at);
        h.run_steps(2);
        assert!(h.state().ui.chrome.home.is_none(), "tapping Home again comes back");
    }

    /// Restore Original in the overflow menu is File › Revert: the file's pixels come back,
    /// and a document with edits asks first (the prompt's Revert answer continues the command).
    #[test]
    fn overflow_menu_restores_the_original_file() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let dir = std::env::temp_dir().join(format!("niveta-mobile-revert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("original.png");
        let img = niveta_codecs::Image::from_u8(16, 16, niveta_codecs::ChannelLayout::Rgba, [255u8, 0, 0, 255].repeat(256)).unwrap();
        let png = niveta_codecs::encode(&img, niveta_codecs::Format::Png, &niveta_codecs::EncodeOptions::default()).unwrap();
        std::fs::write(&path, &png).unwrap();
        let import = |name: &str, bytes: &[u8]| niveta_io::import(name, bytes).map(|r| (r.document, r.warnings)).map_err(|e| e.to_string());
        let mut a = NivetaApp::new(niveta_engine::Session::new(), crate::Services { import: Some(Box::new(import)), ..Default::default() });
        a.open_path(&path.to_string_lossy()).unwrap();
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
                crate::discard_ui::show(app, ui.ctx());
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
        h.run_steps(8);
        let corner = |h: &Harness<'_, NivetaApp>| {
            let st = h.state().session.active().expect("document");
            let img = niveta_compose::thumbnail(&st.doc, 4);
            [img.pixels[0], img.pixels[1], img.pixels[2]]
        };
        let tap = |h: &mut Harness<'_, NivetaApp>, at: egui::Pos2| {
            h.drag_at(at);
            h.run_steps(1);
            h.drop_at(at);
            h.run_steps(3);
        };
        assert_eq!(corner(&h), [255, 0, 0], "the card opens the file itself");
        h.state_mut().run("edit.fill", json!({"color": "#00ff00"})).unwrap();
        h.run_steps(2);
        assert_eq!(corner(&h), [0, 255, 0], "the edit landed");
        // The icon button carries no accesskit label: the ellipsis sits at the header's right.
        tap(&mut h, egui::pos2(332.0, 26.0));
        let item = h.get_by_label("Restore Original").rect().center();
        tap(&mut h, item);
        assert!(h.state().discard.is_some(), "unsaved edits ask before they are thrown away");
        let prompt = h.get_by_label("(R)evert").rect().center();
        tap(&mut h, prompt);
        assert!(h.state().discard.is_none());
        assert_eq!(corner(&h), [255, 0, 0], "the original is back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The histogram/slider adjustment editors (Levels, Threshold, Gradient Map, Color Lookup)
    /// used to hug the left edge of the sheet: their content caps at 300 pt. A wider sheet
    /// (tablet, landscape phone) centres that column instead.
    #[test]
    fn sheet_centres_narrow_adjustment_editors() {
        use egui_kittest::kittest::Queryable;
        for (kind, probe) in [("levels", "Output Levels:"), ("threshold", "Threshold Level"), ("gradientMap", "Preset:"), ("colorLookup", "3D LUT File")] {
            let mut a = app();
            a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
            a.run(&format!("layer.newAdjustmentLayer.{kind}"), json!({})).unwrap();
            a.ui.mobile.panel = Some(crate::dock::Group::Properties);
            a.ui.dock_tabs.properties = 0;
            let mut h = Harness::builder().with_size(vec2(600.0, 900.0)).build_ui_state(
                |ui, app: &mut NivetaApp| {
                    if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                        return;
                    }
                    header(app, ui);
                    tool_bar(app, ui);
                    sheet(app, ui);
                    crate::canvas::document_area(app, ui);
                },
                a,
            );
            NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
            h.run_steps(8);
            // A 300 pt column on a 600 pt screen starts ~150 pt in (the scroll bar shaves a few
            // points off the body's right); the probe sits at its left.
            let content = h.query_all_by_label(probe).last().unwrap_or_else(|| panic!("{kind}: {probe}")).rect();
            assert!((content.min.x - 150.0).abs() <= 6.0, "{kind}: {probe} at {content:?}");
        }
    }

    /// The overflow menu keeps the eight transform commands in one row: they ate the
    /// phone screen. The list opens in place, under its own row, and the group is
    /// greyed out as a whole when nothing can be transformed.
    #[test]
    fn overflow_menu_groups_the_transforms() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        // A layer of its own: the background layer cannot be transformed, and the
        // group would stay greyed out.
        a.run("layer.new.layer", json!({"name": "Layer"})).unwrap();
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let tap = |h: &mut Harness<'_, NivetaApp>, at: egui::Pos2| {
            h.drag_at(at);
            h.run_steps(1);
            h.drop_at(at);
            h.run_steps(3);
        };
        tap(&mut h, egui::pos2(332.0, 26.0));
        assert!(h.query_by_label("Transform").is_some(), "the group is one row");
        assert!(h.query_by_label("Scale").is_none(), "the list starts closed");
        let group = h.get_by_label("Transform").rect().center();
        tap(&mut h, group);
        assert!(h.query_by_label("Scale").is_some(), "the list opens in place");
        assert!(h.query_by_label("Warp").is_some(), "every transform has a row");
        // The group's own rows sit on the menu's left axis, like the rows above them.
        let scale = h.get_by_label("Scale").rect();
        let fit = h.get_by_label("Fit on Screen").rect();
        assert!((scale.min.x - fit.min.x).abs() <= 2.0, "the transform rows are on the menu's axis: {scale:?} vs {fit:?}");
        // The search field is a frame on the menu's axis; the magnifier sits one
        // padding inside it (the button's own frame adds a point to its rect).
        let search = h.get_by_label("Search commands, tools and panels…").rect();
        let fit = h.get_by_label("Fit on Screen").rect();
        assert!((search.min.x - fit.min.x - SEARCH_PAD).abs() <= 2.0, "the search field is on the menu's axis: {search:?} vs {fit:?}");
    }

    /// The header carries Export, and nothing falls off the screen: the file
    /// name is what gives up the room.
    #[test]
    fn the_header_keeps_its_buttons_on_screen() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let undo = h.get_by_label("Undo").rect();
        let redo = h.get_by_label("Redo").rect();
        let export = h.get_by_label("Export").rect();
        for (label, r) in [("Undo", undo), ("Redo", redo), ("Export", export)] {
            assert!(r.min.x >= 0.0 && r.max.x <= 360.0, "{label} is on screen: {r:?}");
        }
        assert!(undo.width() >= 40.0 && redo.width() >= 40.0, "history buttons remain touch-sized: {undo:?}, {redo:?}");
    }

    #[test]
    fn header_history_buttons_invoke_commands_on_a_narrow_screen() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        a.run("edit.fill", json!({"color": "#00ff00"})).unwrap();
        let mut h = Harness::builder().with_size(vec2(320.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                header(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        let tap = |h: &mut Harness<'_, NivetaApp>, at: egui::Pos2| {
            h.drag_at(at);
            h.run_steps(1);
            h.drop_at(at);
            h.run_steps(3);
        };
        let pixel = |h: &Harness<'_, NivetaApp>| {
            let image = niveta_compose::thumbnail(&h.state().session.active().unwrap().doc, 4);
            [image.pixels[0], image.pixels[1], image.pixels[2]]
        };
        assert_eq!(pixel(&h), [0, 255, 0]);
        for label in ["Undo", "Redo", "Export"] {
            let r = h.get_by_label(label).rect();
            assert!(r.min.x >= 0.0 && r.max.x <= 320.0, "{label} fits at 320 pt: {r:?}");
        }
        let undo = h.get_by_label("Undo").rect().center();
        tap(&mut h, undo);
        assert_ne!(pixel(&h), [0, 255, 0], "Undo button invokes edit.undo");
        let redo = h.get_by_label("Redo").rect().center();
        tap(&mut h, redo);
        assert_eq!(pixel(&h), [0, 255, 0], "Redo button invokes edit.redo");
    }

    fn text_edit() -> crate::state::TextEdit {
        crate::state::TextEdit { layer: 999, caret: 0, anchor: 0, session: "pill".into(), created: false, dragging: false, resize: None, preedit: None }
    }

    /// On phones the options strip leaves crop and inline-type confirm/cancel to the
    /// floating pill: one set of actions, in the pill only, wired to the same handlers.
    #[test]
    fn floating_pill_carries_crop_and_text_actions_on_mobile() {
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 200, "height": 120})).unwrap();
        a.ui.tool = Tool::Crop;
        a.ui.crop_rect = Some([10.0, 20.0, 110.0, 80.0]);
        a.crop.default_frame = false;
        let mut h = Harness::builder().with_size(vec2(360.0, 800.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let ctx = ui.ctx().clone();
                options_strip(app, ui);
                floating_pill(app, &ctx);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        assert_eq!(h.query_all_by_label("Commit crop").count(), 1, "the pill is the only place");
        assert_eq!(h.query_all_by_label("Cancel crop").count(), 1, "the pill is the only place");
        h.get_by_label("Commit crop").click();
        h.run_steps(2);
        assert!(h.state().ui.crop_rect.is_none(), "the pill commits the crop");
        assert_eq!(h.state().session.active().unwrap().doc.size.width, 100);
        assert!(h.query_by_label("Commit crop").is_none(), "the pill closes with the crop");

        h.state_mut().ui.text_edit = Some(text_edit());
        h.run_steps(2);
        assert_eq!(h.query_all_by_label("Commit text").count(), 1, "the pill is the only place");
        assert_eq!(h.query_all_by_label("Cancel text").count(), 1, "the pill is the only place");
        h.get_by_label("Cancel text").click();
        h.run_steps(2);
        assert!(h.state().ui.text_edit.is_none(), "the pill cancels the edit");
    }

    /// Wide windows keep the options bar's own crop and type confirm/cancel buttons.
    #[test]
    fn options_bar_keeps_crop_and_text_actions_on_desktop() {
        use egui_kittest::kittest::Queryable;
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let mut a = app();
        a.run("file.new", json!({"width": 200, "height": 120})).unwrap();
        a.ui.tool = Tool::Crop;
        let mut h = Harness::builder().with_size(vec2(900.0, 60.0)).build_ui_state(
            |ui, app: &mut NivetaApp| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                crate::panels::options_bar(app, ui);
            },
            a,
        );
        NivetaApp::setup_context(&h.ctx, crate::theme::ThemeKind::Pro);
        h.run_steps(8);
        assert_eq!(h.query_all_by_label("Commit crop").count(), 1);
        assert_eq!(h.query_all_by_label("Cancel crop").count(), 1);

        h.state_mut().ui.tool = Tool::Type;
        h.state_mut().ui.text_edit = Some(text_edit());
        h.run_steps(4);
        assert_eq!(h.query_all_by_label("Commit text").count(), 1);
        assert_eq!(h.query_all_by_label("Cancel text").count(), 1);
    }
}
