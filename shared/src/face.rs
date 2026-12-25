//! What the lock screen and the sign-in screen look like.
mod news;

use crate::news::{News, Press};
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

const FIELD: egui::Vec2 = vec2(300.0, 44.0);
const DOT: f32 = 4.0;
const DOT_STEP: f32 = 14.0;
const BUTTON: f32 = 34.0;
const EDGE: f32 = 24.0;
const WRONG: Color32 = Color32::from_rgb(255, 174, 160);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    /// Waits for the person.
    #[default]
    Ready,
    Checking,
    /// Says what went wrong with the last try.
    Wrong(String),
}

/// What can be done besides typing. A lock screen offers only the song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PersonBefore,
    PersonAfter,
    /// The next desktop to start.
    Session,
    Sleep,
    Restart,
    ShutDown,
    /// The player that runs on the desktop.
    Song(Press),
}

impl Action {
    const POWER: [(Self, &str); 3] = [
        (Self::Sleep, "Sleep"),
        (Self::Restart, "Restart"),
        (Self::ShutDown, "Shut down"),
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub time: String,
    pub date: String,
    pub name: String,
    pub letters: usize,
    /// The typed text, only for questions whose answer is no secret.
    pub open: Option<String>,
    pub mood: Mood,
    /// What the empty field asks for.
    pub ask: String,
    /// Something to do, such as touching a key.
    pub note: String,
    pub caps: bool,
    /// The keyboard language, when there are several.
    pub layout: String,
    /// There is somebody else to choose.
    pub people: bool,
    /// The desktop that starts, when there is one to choose.
    pub session: String,
    /// The computer can be turned off here.
    pub power: bool,
    pub news: News,
    /// Under the mouse.
    pub hover: Option<Action>,
    /// Chosen with the keyboard. Without one, keys go to the field.
    pub focus: Option<Action>,
}

impl Face {
    /// Everything that can be chosen, in the order of the Tab key.
    pub fn actions(&self) -> Vec<Action> {
        let mut all = Vec::new();
        if self.people {
            all.extend([Action::PersonBefore, Action::PersonAfter]);
        }
        if !self.session.is_empty() {
            all.push(Action::Session);
        }
        if self.power {
            all.extend(Action::POWER.map(|(action, _)| action));
        }
        all.extend(self.news.presses().into_iter().map(Action::Song));
        all
    }

    /// Draws everything, and returns where it can be clicked.
    pub fn show(&self, ui: &mut Ui) -> Vec<(Rect, Action)> {
        let mut places = Vec::new();
        let palette = wiz_ui::palette(ui.ctx());
        let area = ui.ctx().content_rect();
        let font = |size, weight| wiz_ui::fonts::font(ui.ctx(), size, weight);
        let middle = area.center().x;
        let line = |y: f32, text: &str, font: FontId, color: Color32| {
            // A long text gets smaller instead of leaving the screen.
            let mut font = font;
            let width = |font: &FontId| {
                let galley = ui
                    .painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), color);
                galley.size().x
            };
            let most = (area.width() - 32.0).max(1.0);
            let wide = width(&font);
            if wide > most {
                font.size *= most / wide;
            }
            ui.painter()
                .text(pos2(middle, y), Align2::CENTER_CENTER, text, font, color);
        };
        let top = area.top() + area.height() * 0.28;
        line(top, &self.time, font(84.0, 650.0), palette.text);
        line(top + 62.0, &self.date, font(19.0, 450.0), palette.muted);

        let y = area.top() + area.height() * 0.62;
        line(y - 50.0, &self.name, font(19.0, 600.0), palette.text);
        let size = vec2(FIELD.x.min(area.width() - 32.0), FIELD.y);
        let field = Rect::from_center_size(pos2(middle, y), size);
        self.field(ui, field);

        let (text, color) = match &self.mood {
            Mood::Wrong(text) => (text.as_str(), WRONG),
            Mood::Checking => ("Checking", palette.muted),
            Mood::Ready => (self.note.as_str(), palette.text),
        };
        line(y + 44.0, text, font(14.0, 450.0), color);
        if self.caps {
            let text = "Caps Lock is on";
            line(y + 68.0, text, font(14.0, 450.0), palette.text);
        }
        self.notes(ui, top + 88.0, y - 76.0);
        places.extend(self.player(ui, y + 88.0));
        let mut right = area.right() - EDGE;
        let bottom = area.bottom() - EDGE;
        if !self.layout.is_empty() {
            let at = pos2(right, bottom - BUTTON / 2.0);
            let font = font(14.0, 600.0);
            let drawn =
                ui.painter()
                    .text(at, Align2::RIGHT_CENTER, &self.layout, font, palette.muted);
            right = drawn.left() - 16.0;
        }
        if self.people {
            let side = FIELD.x.min(area.width() - 32.0) / 2.0 - BUTTON / 2.0;
            for (action, way) in [(Action::PersonBefore, -1.0), (Action::PersonAfter, 1.0)] {
                let at = pos2(middle + side * way, y - 50.0);
                let place = Rect::from_center_size(at, vec2(BUTTON, BUTTON));
                let color = self.ground(ui, place, action);
                let tip = at + vec2(3.0 * way, 0.0);
                let back = -6.0 * way;
                let points = vec![tip + vec2(back, -6.0), tip, tip + vec2(back, 6.0)];
                ui.painter()
                    .add(Shape::line(points, Stroke::new(2.0_f32, color)));
                places.push((place, action));
            }
        }
        if self.power {
            for (action, text) in Action::POWER.into_iter().rev() {
                let place = self.button(ui, text, action, right, bottom, f32::INFINITY);
                right = place.left() - 8.0;
                places.push((place, action));
            }
        }
        if !self.session.is_empty() {
            let left = area.left() + EDGE;
            let text = format!("Desktop: {}", self.session);
            // It ends where the other buttons begin.
            let place = self.button(ui, &text, Action::Session, f32::NAN, bottom, right - left);
            places.push((place, Action::Session));
        }
        places
    }

    /// A button that ends at `right`, or starts at the left edge without one.
    fn button(
        &self,
        ui: &Ui,
        text: &str,
        action: Action,
        right: f32,
        bottom: f32,
        most: f32,
    ) -> Rect {
        let palette = wiz_ui::palette(ui.ctx());
        let font = wiz_ui::fonts::font(ui.ctx(), 14.0, 550.0);
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, palette.text);
        let size = vec2((galley.size().x + 28.0).min(most.max(BUTTON)), BUTTON);
        let left = if right.is_nan() {
            ui.ctx().content_rect().left() + EDGE
        } else {
            right - size.x
        };
        let place = Rect::from_min_size(pos2(left, bottom - BUTTON), size);
        let color = self.ground(ui, place, action);
        let at = pos2(
            place.left() + 14.0,
            place.center().y - galley.size().y / 2.0,
        );
        let inside = place.shrink2(vec2(12.0, 0.0));
        ui.painter()
            .with_clip_rect(inside)
            .galley_with_override_text_color(at, galley, color);
        place
    }

    /// The ground of something to click, and the color of what is on it.
    fn ground(&self, ui: &Ui, place: Rect, action: Action) -> Color32 {
        let palette = wiz_ui::palette(ui.ctx());
        let hover = self.hover == Some(action);
        let focus = self.focus == Some(action);
        if hover || focus {
            ui.painter().rect_filled(place, 8, palette.surface);
        }
        if focus {
            let line = Stroke::new(1.5_f32, palette.accent);
            ui.painter().rect_stroke(place, 8, line, StrokeKind::Inside);
        }
        if hover || focus {
            palette.text
        } else {
            palette.muted
        }
    }

    fn field(&self, ui: &Ui, field: Rect) {
        let palette = wiz_ui::palette(ui.ctx());
        let painter = ui.painter().with_clip_rect(field);
        let line = match self.mood {
            Mood::Wrong(_) => WRONG,
            Mood::Checking => palette.line,
            // The keyboard is somewhere else.
            Mood::Ready if self.focus.is_some() => palette.line,
            Mood::Ready => palette.accent,
        };
        painter.rect(
            field,
            10,
            palette.surface,
            Stroke::new(1.5_f32, line),
            StrokeKind::Inside,
        );
        let font = wiz_ui::fonts::font(ui.ctx(), 15.0, 450.0);
        if self.letters == 0 {
            let at = field.center();
            painter.text(at, Align2::CENTER_CENTER, &self.ask, font, palette.muted);
        } else if let Some(open) = &self.open {
            let at = field.center();
            painter.text(at, Align2::CENTER_CENTER, open, font, palette.text);
        } else {
            for at in dots(self.letters, field) {
                painter.circle_filled(at, DOT, palette.text);
            }
        }
    }
}

/// A place for each letter. The row stops growing when the field is full, so
/// it says no more than that a long password was typed.
fn dots(letters: usize, field: Rect) -> impl Iterator<Item = Pos2> {
    let most = ((field.width() - 32.0) / DOT_STEP).max(1.0) as usize;
    let count = letters.min(most);
    let first = field.center().x - (count.saturating_sub(1)) as f32 * DOT_STEP / 2.0;
    (0..count).map(move |index| pos2(first + index as f32 * DOT_STEP, field.center().y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_stay_in_the_field() {
        let field = Rect::from_min_size(pos2(100.0, 50.0), FIELD);
        for letters in [0, 1, 8, 19, 500] {
            let all: Vec<_> = dots(letters, field).collect();
            assert!(all.iter().all(|at| field.shrink(8.0).contains(*at)));
            assert_eq!(all.len(), letters.min(19), "{letters}");
        }
    }
}
