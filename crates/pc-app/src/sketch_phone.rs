//! The sketch editor on a small screen: rows of one finger's height over and under the view, and the numbers in a
//! panel that is folded away while it is not needed.

use egui::containers::menu::{MenuButton, MenuConfig};
use egui::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use egui::{Align, Button, Label, Layout, Panel, PopupCloseBehavior, ScrollArea, TextStyle, Ui, Vec2};

use crate::field;
use crate::sketch_panel::freedom_text;
use crate::{App, Platform, strings, theme};

/// Below this height the wide layout leaves too little for the drawing.
pub(crate) const LOW: f32 = 500.0;
/// From this width on, all tools are in one row.
const ONE_ROW: f32 = 600.0;
/// From this height on, there is room for the panel and the drawing.
const ROOMY: f32 = 1000.0;
/// Part of the height that the panel takes, and what it needs at least to show a number.
const SHARE: f32 = 0.4;
const LEAST: f32 = 100.0;
const SIDE: f32 = 300.0;

/// Whether the panel with the constraints and numbers is shown.
#[derive(Default)]
pub(crate) struct Details {
    /// What the user chose; None leaves it to the size of the screen.
    chosen: Option<bool>,
    /// Shown only until a number is entered.
    lent: bool,
}

/// A row that scrolls sideways when it is too long.
fn sideways(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ScrollArea::horizontal()
        .id_salt(name)
        .auto_shrink([false, true])
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource { drag: DragScroll::Always, ..Default::default() })
        .show(ui, |ui| ui.horizontal(add));
}

impl<P: Platform> App<P> {
    /// Everything around the view.
    pub(crate) fn phone_panels(&mut self, ui: &mut Ui) {
        let Vec2 { x: width, y: height } = ui.available_size();
        let one_row = width >= ONE_ROW;
        let roomy = height >= ROOMY;
        let shown = self.details_shown(ui, roomy);

        Panel::top("phone bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                self.history_buttons(ui);
                if self.button(ui, strings::FIT) {
                    self.viewport.fit = true;
                }
                self.phone_menu(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.finish_button(ui);
                    if one_row {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            sideways(ui, "tools", |ui| self.tool_buttons(ui));
                        });
                    }
                });
            });
        });
        if !one_row {
            Panel::top("phone tools").show(ui, |ui| sideways(ui, "tools", |ui| self.tool_buttons(ui)));
        }

        let beside = one_row && height < LOW;
        if shown && !beside {
            let size = ((ui.available_height() - theme::FINGER) * SHARE).max(LEAST);
            Panel::bottom("phone details").exact_size(size).show(ui, |ui| self.phone_details(ui));
        }
        // Always as high, so that nothing moves when something is selected.
        let rows = match (roomy, one_row) {
            (false, _) => 1.0,
            (true, true) => 2.0,
            (true, false) => 3.0,
        };
        let size = rows * (theme::FINGER + ui.spacing().item_spacing.y);
        Panel::bottom("phone hint").exact_size(size).show(ui, |ui| {
            if roomy {
                ui.horizontal_wrapped(|ui| {
                    self.details_button(ui, shown);
                    self.phone_choice(ui);
                });
            } else {
                ui.horizontal(|ui| {
                    self.details_button(ui, shown);
                    sideways(ui, "choice", |ui| self.phone_choice(ui));
                });
            }
        });
        if shown && beside {
            Panel::right("phone details beside").exact_size(SIDE).show(ui, |ui| self.phone_details(ui));
        }
        self.sketch_message(ui);
    }

    /// The panel comes by itself for a number that is entered, and goes again after it.
    fn details_shown(&mut self, ui: &Ui, roomy: bool) -> bool {
        let editing = std::mem::take(&mut self.editing) || field::is_wanted(ui);
        let open = self.details.chosen.unwrap_or(roomy);
        let refused = self.drafts.iter().any(|(t, d)| t.is_number() && d.problem.is_some());
        // Nothing moves away under a finger.
        let held = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
        self.details.lent = !open && (editing || self.details.lent && (refused || held));
        open || self.details.lent
    }

    fn details_button(&mut self, ui: &mut Ui, shown: bool) {
        let text = format!("{} {}", if shown { "▼" } else { "▲" }, strings::DETAILS);
        let response = ui.button(text);
        self.note(strings::DETAILS, &response);
        if response.clicked() {
            self.use_drafts();
            self.details = Details { chosen: Some(!shown), lent: false };
        }
    }

    fn phone_details(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        self.places.insert("details".into(), rect);
        // Whoever touches it wants to do more in it.
        let touched = ui
            .input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| rect.contains(p)));
        if touched {
            self.details = Details { chosen: Some(true), lent: false };
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.sketch_properties(ui));
    }

    /// What can be done with the selected parts, or what to do next.
    fn phone_choice(&mut self, ui: &mut Ui) {
        let Some(editor) = &self.editor else { return };
        let count = editor.selection.len();
        if count > 0 {
            self.delete_button(ui);
            let corner = self.corner_buttons(ui, false);
            if self.constraint_choice(ui, false) == 0 && !corner {
                ui.weak(strings::selected(count));
            }
            return;
        }
        let dof = editor.analysis.dof;
        let freedom = freedom_text(ui, dof, strings::short_freedom(dof)).text_style(TextStyle::Small);
        let hint = egui::RichText::new(strings::short_hint(editor.tool, editor.placed())).small();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(6.0);
            ui.add(Label::new(freedom).extend());
            let hint = ui.add(Label::new(hint).extend());
            self.note("hint", &hint);
        });
    }

    /// What is seldom needed while drawing.
    fn phone_menu(&mut self, ui: &mut Ui) {
        // The name is typed in it, so a click inside does not close it.
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let (response, _) = MenuButton::from_button(Button::new(strings::MENU)).config(config).ui(ui, |ui| {
            ui.horizontal(|ui| self.name_field(ui));
            if self.file_buttons(ui) | self.help_buttons(ui) {
                ui.close();
            }
        });
        self.note(strings::MENU, &response);
    }
}
