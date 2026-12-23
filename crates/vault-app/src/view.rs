//! Draws the window. Changes nothing: what the user does comes back as actions.

use crate::action::Action;
use crate::state::State;
use chrono::{DateTime, Local};
use eframe::egui::{
    self, Align, Button, Color32, ComboBox, Frame, Key, Label, Layout, Margin, Modal, Panel, Rect,
    Response, RichText, ScrollArea, Sense, TextEdit, Ui, UiBuilder, WidgetInfo, vec2,
};
use std::path::Path;
use vault_core::{App, Asset, Folder, Kind, ScanReport, Sort};

const ROW: f32 = 26.0;
const ACCENT: Color32 = Color32::from_rgb(92, 124, 250);
const WEAK: Color32 = Color32::from_rgb(150, 156, 170);
const WARNING: Color32 = Color32::from_rgb(240, 180, 90);

/// Colours and spacing of the whole program.
pub fn set_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = Color32::from_rgb(24, 26, 32);
        visuals.window_fill = Color32::from_rgb(32, 35, 43);
        visuals.extreme_bg_color = Color32::from_rgb(16, 17, 22);
        visuals.faint_bg_color = Color32::from_rgb(29, 31, 38);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke.color = Color32::WHITE;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        // Text is not for selecting here; it would get in the way of the rows.
        style.interaction.selectable_labels = false;
    });
}

/// Draws everything and returns what the user did.
pub fn show(ui: &mut Ui, state: &State) -> Vec<Action> {
    let mut actions = Vec::new();
    let out = &mut actions;
    if let Some(text) = &state.fatal {
        egui::CentralPanel::default().show(ui, |ui| {
            message(ui, "The archive cannot be opened", text);
        });
        return actions;
    }
    let folders = state.folders.as_deref();
    Panel::left("folders")
        .default_size(230.0)
        .size_range(170.0..=420.0)
        .show(ui, |ui| folder_list(ui, state, out));
    Panel::bottom("status").show(ui, |ui| status(ui, state, out));
    Panel::top("search").show(ui, |ui| {
        ui.add_space(6.0);
        search_field(ui, state, out);
        filters(ui, state, out);
        problems(ui, state, out);
        ui.add_space(4.0);
    });
    egui::CentralPanel::default().show(ui, |ui| match folders {
        None => message(ui, "Opening the archive …", ""),
        Some([]) => {
            message(
                ui,
                "Your archive is empty",
                "Add the folders where your sounds, songs, presets and game assets are. \
                 Vaultiton only reads them: nothing is moved or changed.",
            );
            ui.vertical_centered(|ui| {
                add_folder(ui, state, out);
            });
        }
        Some(_) if state.page.assets.is_empty() => {
            if state.is_busy() {
                message(ui, "Looking for files …", "");
            } else {
                nothing_found(ui, state, out);
            }
        }
        Some(_) => asset_list(ui, &state.page.assets),
    });
    remove_dialog(ui, state, out);
    actions
}

fn message(ui: &mut Ui, title: &str, text: &str) {
    ui.add_space(ui.available_height() * 0.28);
    ui.vertical_centered(|ui| {
        ui.set_max_width(440.0);
        ui.label(RichText::new(title).size(20.0).strong());
        ui.label(RichText::new(text).color(WEAK));
        ui.add_space(8.0);
    });
}

fn nothing_found(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    let query = &state.query;
    if query.text.trim().is_empty() && query.app.is_none() && query.kind.is_none() {
        let text = "There are no sounds, songs, presets or game assets in your folders yet.";
        return message(ui, "No files found", text);
    }
    message(ui, "Nothing found", "Try another word or fewer filters.");
    ui.vertical_centered(|ui| {
        if ui.button("Clear search and filters").clicked() {
            out.push(Action::ClearFilters);
        }
    });
}

fn add_folder(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    let button = Button::new(RichText::new("Add folder …").color(Color32::WHITE)).fill(ACCENT);
    let ready = state.folders.is_some() && !state.picking;
    if ui.add_enabled(ready, button).clicked() {
        out.push(Action::PickFolder);
    }
}

fn folder_list(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    let folders = state.folders.as_deref().unwrap_or_default();
    ui.add_space(8.0);
    ui.label(RichText::new("Vaultiton").size(20.0).strong());
    ui.add_space(8.0);
    ui.label(RichText::new("Folders").color(WEAK));
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.add_space(8.0);
        // An empty archive has this button in the middle.
        if !folders.is_empty() {
            ui.horizontal(|ui| {
                add_folder(ui, state, out);
                let refresh = ui.add_enabled(state.scans == 0, Button::new("Rescan"));
                if refresh
                    .on_hover_text("Look for new and changed files")
                    .clicked()
                {
                    out.push(Action::Rescan);
                }
            });
        }
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                for folder in folders {
                    folder_row(ui, folder, out);
                }
            });
        });
    });
}

fn folder_row(ui: &mut Ui, folder: &Folder, out: &mut Vec<Action>) {
    let name = folder_name(&folder.root);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let remove = ui
                .add(Button::new(RichText::new("×").size(18.0).color(WEAK)).frame(false))
                .on_hover_text("Remove from the archive. The files stay on your disk.");
            let label = format!("Remove {name}");
            remove.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &label));
            if remove.clicked() {
                out.push(Action::AskRemoveFolder(folder.id));
            }
            ui.label(RichText::new(grouped(folder.files)).color(WEAK));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(&name).truncate())
                    .on_hover_text(folder.root.to_string_lossy());
            });
        });
    });
}

fn search_field(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    let mut text = state.query.text.clone();
    let field = TextEdit::singleline(&mut text)
        .hint_text("Search by name, folder, tag, note or preset …")
        .margin(Margin::symmetric(10, 8))
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &state.query.text, &state.query.text, "");
        info.label = Some("Search".into());
        info
    });
    if response.changed() {
        out.push(Action::SetText(text));
    }
    if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::F)) {
        response.request_focus();
    }
}

fn filters(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    let query = &state.query;
    ui.horizontal_wrapped(|ui| {
        let suite = App::ALL.iter().map(|app| (Some(*app), app.label()));
        for (app, label) in std::iter::once((None, "All")).chain(suite) {
            let button = Button::selectable(query.app == app, label).frame_when_inactive(true);
            if ui.add(button).clicked() {
                out.push(Action::SetApp(app));
            }
        }
        ui.separator();
        let current = query.kind.map_or("All types", Kind::label);
        let kinds = ComboBox::from_id_salt("kind")
            .selected_text(current)
            .height(400.0)
            .show_ui(ui, |ui| {
                let kinds = Kind::ALL.iter().map(|kind| (Some(*kind), kind.label()));
                for (kind, label) in std::iter::once((None, "All types")).chain(kinds) {
                    if ui.selectable_label(query.kind == kind, label).clicked() {
                        out.push(Action::SetKind(kind));
                    }
                }
            });
        name_menu(&kinds.response, "File type", current);
        let order = ComboBox::from_id_salt("sort")
            .selected_text(sort_label(query.sort))
            .show_ui(ui, |ui| {
                for sort in [Sort::Name, Sort::Newest] {
                    let selected = query.sort == sort;
                    if ui.selectable_label(selected, sort_label(sort)).clicked() {
                        out.push(Action::SetSort(sort));
                    }
                }
            });
        name_menu(&order.response, "Order", sort_label(query.sort));
    });
}

/// Tells screen readers and the remote control what a menu is for.
fn name_menu(menu: &Response, name: &str, current: &str) {
    menu.widget_info(|| {
        let mut info = WidgetInfo::labeled(egui::Role::ComboBox, true, name);
        info.current_text_value = Some(current.into());
        info
    });
}

fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => "Sort by name",
        Sort::Newest => "Newest first",
    }
}

fn problems(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    if state.problems.is_empty() {
        return;
    }
    Frame::new()
        .fill(Color32::from_rgb(56, 44, 26))
        .corner_radius(4.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.button("Dismiss").clicked() {
                    out.push(Action::DismissProblems);
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    for problem in &state.problems {
                        ui.add(Label::new(RichText::new(problem).color(WARNING)).wrap());
                    }
                });
            });
        });
}

fn status(ui: &mut Ui, state: &State, out: &mut Vec<Action>) {
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.label(count_text(state.page.assets.len(), state.page.total));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if state.scans > 0 {
                if ui.button("Cancel").clicked() {
                    out.push(Action::CancelScans);
                }
                let text = match &state.progress {
                    Some((root, found)) => {
                        format!("Scanning {}: {} files", folder_name(root), grouped(*found))
                    }
                    None => "Scanning …".into(),
                };
                ui.label(text);
                ui.spinner();
            } else if let Some(report) = &state.last_scan {
                ui.label(RichText::new(report_text(report)).color(WEAK));
            }
        });
    });
    ui.add_space(3.0);
}

fn asset_list(ui: &mut Ui, assets: &[Asset]) {
    let width = ui.available_width() - ui.spacing().scroll.bar_width - 8.0;
    let columns = Columns::new(width);
    let (header, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
    let titles = ["Name", "Program", "Type", "Folder", "Size", "Changed"];
    for (rect, title) in columns.cells(header).into_iter().zip(titles) {
        cell(ui, rect, RichText::new(title).color(WEAK));
    }
    ui.separator();
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, ROW, assets.len(), |ui, rows| {
            for index in rows {
                if let Some(asset) = assets.get(index) {
                    asset_row(ui, &columns, asset, index % 2 == 1);
                }
            }
        });
}

fn asset_row(ui: &mut Ui, columns: &Columns, asset: &Asset, striped: bool) {
    let (rect, row) = ui.allocate_exact_size(vec2(columns.width, ROW), Sense::hover());
    // `contains_pointer` and not `hovered`: the labels on top take the hover.
    let fill = if row.contains_pointer() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else if striped {
        ui.visuals().faint_bg_color
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    let [name, app, kind, folder, size, changed] = columns.cells(rect);
    cell(ui, name, RichText::new(&asset.name).strong());
    cell(
        ui,
        app,
        RichText::new(asset.app.label()).color(color(asset.app)),
    );
    cell(ui, kind, RichText::new(asset.kind.label()));
    cell(ui, folder, RichText::new(&asset.folder).color(WEAK));
    cell(ui, size, RichText::new(size_text(asset.size)).color(WEAK));
    let date = RichText::new(date_text(asset.modified_ms)).color(WEAK);
    cell(ui, changed, date);
    row.on_hover_ui_at_pointer(|ui| {
        ui.label(asset.path.to_string_lossy());
        for (what, text) in [("Name", &asset.title), ("Category", &asset.category)] {
            if !text.is_empty() {
                ui.label(RichText::new(format!("{what}: {text}")).color(WEAK));
            }
        }
    });
}

fn cell(ui: &mut Ui, rect: Rect, text: RichText) {
    let layout = Layout::left_to_right(Align::Center);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    ui.add(Label::new(text).truncate().show_tooltip_when_elided(false));
}

/// Where the columns of the list are. Name and folder share what is left.
struct Columns {
    width: f32,
    widths: [f32; 6],
}

impl Columns {
    const GAP: f32 = 12.0;

    fn new(width: f32) -> Self {
        let fixed = [76.0, 112.0, 70.0, 116.0];
        let rest = width - fixed.iter().sum::<f32>() - 7.0 * Self::GAP;
        let rest = rest.max(120.0);
        let [app, kind, size, changed] = fixed;
        Self {
            width,
            widths: [rest * 0.5, app, kind, rest * 0.5, size, changed],
        }
    }

    fn cells(&self, row: Rect) -> [Rect; 6] {
        let mut x = row.left() + Self::GAP;
        self.widths.map(|width| {
            let rect = Rect::from_x_y_ranges(x..=x + width, row.y_range());
            x += width + Self::GAP;
            rect
        })
    }
}

fn remove_dialog(ui: &Ui, state: &State, out: &mut Vec<Action>) {
    let Some(folder) = state.folder_to_remove() else {
        return;
    };
    let dialog = Modal::new(egui::Id::unique("remove folder")).show(ui.ctx(), |ui| {
        ui.set_width(400.0);
        let name = folder_name(&folder.root);
        ui.heading(format!("Remove \"{name}\" from the archive?"));
        ui.add_space(4.0);
        ui.label("Your files stay on the disk as they are. Only their entries here go away.");
        if folder.annotated > 0 {
            let text = format!(
                "{} with your favourites, tags or notes: these will be lost.",
                files(folder.annotated)
            );
            ui.label(RichText::new(text).color(WARNING));
        }
        ui.add_space(10.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let remove = RichText::new("Remove").color(Color32::WHITE);
            let remove = Button::new(remove).fill(Color32::from_rgb(176, 58, 58));
            if ui.add(remove).clicked() {
                out.push(Action::ConfirmRemoveFolder);
            }
            if ui.button("Keep").clicked() {
                out.push(Action::KeepFolder);
            }
        });
    });
    if dialog.should_close() {
        out.push(Action::KeepFolder);
    }
}

fn color(app: App) -> Color32 {
    match app {
        App::Ambiton => Color32::from_rgb(245, 160, 90),
        App::Soundify => Color32::from_rgb(190, 140, 250),
        App::Musiton => Color32::from_rgb(110, 210, 150),
        App::Ungine => Color32::from_rgb(110, 180, 250),
        App::Other => WEAK,
    }
}

fn folder_name(root: &Path) -> String {
    let name = root.file_name().unwrap_or(root.as_os_str());
    name.to_string_lossy().into_owned()
}

fn count_text(shown: usize, total: u64) -> String {
    if total > shown as u64 {
        let (first, total) = (grouped(shown as u64), grouped(total));
        return format!("First {first} of {total} files. Search to see fewer.");
    }
    files(total)
}

fn files(count: u64) -> String {
    let noun = if count == 1 { "file" } else { "files" };
    format!("{} {noun}", grouped(count))
}

fn report_text(report: &ScanReport) -> String {
    let mut parts = vec![if report.cancelled {
        "Scan cancelled".to_owned()
    } else {
        "Up to date".to_owned()
    }];
    for (count, what) in [
        (report.added, "new"),
        (report.changed, "changed"),
        (report.removed, "gone"),
        (report.unreadable, "not readable"),
    ] {
        if count > 0 {
            parts.push(format!("{} {what}", grouped(count)));
        }
    }
    parts.join(" · ")
}

/// `1234567` as `1,234,567`.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn size_text(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if value < 1000.0 {
            let decimals = usize::from(unit != "B" && value < 99.95);
            return format!("{value:.decimals$} {unit}");
        }
        value /= 1000.0;
    }
    format!("{value:.1} TB")
}

fn date_text(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(String::new, |time| {
        let local = time.with_timezone(&Local);
        local.format("%Y-%m-%d %H:%M").to_string()
    })
}

#[cfg(test)]
mod tests;
