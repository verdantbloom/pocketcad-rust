//! Text fields that keep what is typed until it is used, and say why it was refused.

use std::collections::HashMap;

use egui::text::{CCursor, CCursorRange};
use egui::{Id, Key, Modifiers, Response, TextEdit, Ui};
use pc_geom::Vec2;

use crate::{strings, theme};

/// What a text field edits. Features are named by their position in the document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Name,
    /// `path` leads to the number inside the feature, such as `["translate", "0"]`.
    Number {
        feature: usize,
        path: &'static [&'static str],
    },
    Points {
        feature: usize,
    },
    /// A number of an entity or constraint in a sketch.
    Sketch {
        feature: usize,
        id: String,
        field: &'static str,
    },
}

impl Target {
    pub fn is_number(&self) -> bool {
        matches!(self, Self::Number { .. } | Self::Sketch { .. })
    }

    pub fn id(&self) -> Id {
        Id::unique(self)
    }
}

/// Text that is not in the document yet.
#[derive(Clone, Debug)]
pub struct Draft {
    pub text: String,
    /// Why the last attempt to use it was refused.
    pub problem: Option<String>,
}

pub type Drafts = HashMap<Target, Draft>;

/// What the user did with a field.
#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    /// Use the draft now.
    Commit,
    /// Add this to the number.
    Step(f64),
}

pub fn parse_number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// Reads one "x, y" per line. Commas, semicolons and spaces all separate.
pub fn parse_points(text: &str) -> Result<Vec<Vec2>, String> {
    let mut points = Vec::new();
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let numbers: Option<Vec<f64>> = line
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .filter(|part| !part.is_empty())
            .map(parse_number)
            .collect();
        points.push(numbers.and_then(|n| n.try_into().ok()).ok_or_else(|| strings::bad_point(i + 1))?);
    }
    Ok(points)
}

pub fn number_text(number: f64) -> String {
    pc_doc::number_to_json(number).to_string()
}

pub fn points_text(points: &[Vec2]) -> String {
    let lines: Vec<String> =
        points.iter().map(|&[x, y]| format!("{}, {}", number_text(x), number_text(y))).collect();
    lines.join("\n")
}

fn wanted_field() -> Id {
    Id::unique("wanted field")
}

/// Gives a field the focus as soon as it is shown.
pub fn focus(ui: &Ui, target: &Target) {
    ui.data_mut(|d| d.insert_temp(wanted_field(), target.id()));
}

/// Whether a field is about to get the focus, and so has to be shown.
pub fn is_wanted(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp::<Id>(wanted_field())).is_some()
}

/// Shows a field with its draft, or with `current` when there is none.
pub fn show(
    ui: &mut Ui,
    drafts: &mut Drafts,
    target: &Target,
    current: &str,
    width: f32,
) -> (Action, Response) {
    let id = target.id();
    let draft = drafts.get(target);
    let mut text = draft.map_or_else(|| current.to_owned(), |d| d.text.clone());
    let has_problem = draft.is_some_and(|d| d.problem.is_some());
    let is_number = target.is_number();

    let mut action = Action::None;
    if is_number && ui.memory(|m| m.has_focus(id)) {
        for (key, sign) in [(Key::ArrowUp, 1.0), (Key::ArrowDown, -1.0)] {
            for (modifiers, size) in [(Modifiers::SHIFT, 10.0), (Modifiers::NONE, 1.0)] {
                if ui.input_mut(|i| i.consume_key(modifiers, key)) {
                    action = Action::Step(sign * size);
                }
            }
        }
    }

    let mut edit = match target {
        Target::Points { .. } => TextEdit::multiline(&mut text).desired_rows(6),
        _ => TextEdit::singleline(&mut text),
    };
    if has_problem {
        edit = edit.text_color(theme::error(ui.visuals()));
    }
    if theme::is_touch(ui) && !matches!(target, Target::Points { .. }) {
        edit = edit.min_size(egui::vec2(0.0, theme::FINGER)).align(egui::Align2::LEFT_CENTER);
    }
    let mut output = edit.id(id).desired_width(width).show(ui);
    let response = output.response.response;

    if response.changed() {
        drafts.insert(target.clone(), Draft { text: text.clone(), problem: None });
    }
    let wanted = ui.data_mut(|d| d.get_temp::<Id>(wanted_field())) == Some(id);
    if wanted {
        ui.data_mut(|d| d.remove::<Id>(wanted_field()));
        response.request_focus();
        response.scroll_to_me(None);
    }
    if (wanted || response.gained_focus()) && is_number {
        // Typing replaces the number.
        let all = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
        output.state.cursor.set_char_range(Some(all));
        output.state.store(ui.ctx(), id);
    }
    if response.has_focus() {
        // An on-screen keyboard takes room away, and must not leave the field out of sight.
        let room = ui.clip_rect().size();
        if ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<egui::Vec2>(id), room)) != room {
            response.scroll_to_me(None);
        }
    }
    if response.lost_focus() && drafts.contains_key(target) {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            drafts.remove(target);
        } else {
            action = Action::Commit;
        }
    }
    (action, response)
}

/// `hide` leaves out what the message quotes.
pub fn show_problem(ui: &mut Ui, drafts: &Drafts, target: &Target, hide: bool) {
    if let Some(problem) = drafts.get(target).and_then(|d| d.problem.as_ref()) {
        let text = if hide { crate::app::without_quotes(problem) } else { problem.clone() };
        ui.colored_label(theme::error(ui.visuals()), text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_points_are_read_as_people_write_them() {
        assert_eq!(parse_number(" 2.5 "), Some(2.5));
        assert_eq!(parse_number("1e3"), Some(1000.0));
        for bad in ["", "abc", "1,5", "inf", "NaN", "1 2"] {
            assert_eq!(parse_number(bad), None, "{bad}");
        }
        assert_eq!(parse_points("0, 0\n\n10 5\n -1;2 "), Ok(vec![[0.0, 0.0], [10.0, 5.0], [-1.0, 2.0]]));
        assert!(parse_points("0, 0\n1").is_err_and(|e| e.contains("Line 2")));
        assert_eq!(points_text(&[[20.0, 0.1], [0.0, -3.0]]), "20, 0.1\n0, -3");
    }
}
