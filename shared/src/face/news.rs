//! The song and the notifications on the locked screen.
use std::sync::Arc;

use egui::{
    Color32, FontId, Galley, Rect, Stroke, StrokeKind, TextFormat, Ui,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use wiz_ui::Icon;

use super::{Action, BUTTON, EDGE, Face};
use crate::news::{News, Note, Press};

/// Apps at most, and the height that each takes.
const NOTES: usize = 3;
const NOTE: f32 = 34.0;
const NOTE_STEP: f32 = 40.0;
const NOTE_WIDTH: f32 = 460.0;
const PLAYER: egui::Vec2 = vec2(380.0, 64.0);

/// One line that ends with dots when it is too long.
fn short(ui: &Ui, mut job: LayoutJob, width: f32) -> Arc<Galley> {
    job.break_on_newline = false;
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

fn card(ui: &Ui, place: Rect, round: u8) {
    let palette = wiz_ui::palette(ui.ctx());
    let line = Stroke::new(1.0_f32, palette.line);
    ui.painter()
        .rect(place, round, palette.surface, line, StrokeKind::Inside);
}

/// How many apps get their own line, and how many notifications the last line
/// counts instead.
fn split(notes: &[Note], room: f32) -> (usize, u32) {
    let lines = ((room / NOTE_STEP).max(0.0) as usize).min(NOTES);
    if notes.len() <= lines {
        return (notes.len(), 0);
    }
    let shown = lines.saturating_sub(1);
    let rest = notes[shown..].iter().map(|note| note.count);
    let rest = rest.fold(0, u32::saturating_add);
    (shown, if lines == 0 { 0 } else { rest })
}

fn words(note: &Note) -> (String, String) {
    match (note.text.is_empty(), note.count) {
        (true, count) => (note.app.clone(), format!("{count} new")),
        (false, 1) => (note.app.clone(), note.text.clone()),
        (false, count) => (format!("{} ({count})", note.app), note.text.clone()),
    }
}

impl News {
    /// What can be pressed, in the order on the screen.
    pub(super) fn presses(&self) -> Vec<Press> {
        let Some(song) = &self.song else {
            return Vec::new();
        };
        let all = [
            (song.before, Press::Before),
            (song.toggle, Press::Toggle),
            (song.after, Press::After),
        ];
        let can = all.into_iter().filter(|(can, _)| *can);
        can.map(|(_, press)| press).collect()
    }
}

impl Face {
    /// The notifications, in the room between `top` and `bottom`.
    pub(super) fn notes(&self, ui: &Ui, top: f32, bottom: f32) {
        let palette = wiz_ui::palette(ui.ctx());
        let area = ui.ctx().content_rect();
        let (shown, rest) = split(&self.news.notes, bottom - top);
        let strong = wiz_ui::fonts::font(ui.ctx(), 14.0, 600.0);
        let plain = wiz_ui::fonts::font(ui.ctx(), 14.0, 450.0);
        let job = |parts: &[(&str, &FontId, Color32)]| {
            let mut job = LayoutJob::default();
            for (at, (text, font, color)) in parts.iter().enumerate() {
                let space = if at == 0 { 0.0 } else { 8.0 };
                job.append(text, space, TextFormat::simple((*font).clone(), *color));
            }
            job
        };
        let mut lines: Vec<LayoutJob> = self.news.notes[..shown]
            .iter()
            .map(|note| {
                let (app, text) = words(note);
                job(&[
                    (&app, &strong, palette.text),
                    (&text, &plain, palette.muted),
                ])
            })
            .collect();
        if rest > 0 {
            let text = match (shown, rest) {
                (0, 1) => "1 notification".to_owned(),
                (0, rest) => format!("{rest} notifications"),
                (_, rest) => format!("{rest} more"),
            };
            lines.push(job(&[(&text, &plain, palette.muted)]));
        }
        let widest = NOTE_WIDTH.min(area.width() - 32.0);
        let first = (top + bottom - lines.len() as f32 * NOTE_STEP) / 2.0;
        for (at, line) in lines.into_iter().enumerate() {
            let galley = short(ui, line, widest - 28.0);
            let size = vec2(galley.size().x + 28.0, NOTE);
            let middle = first + (at as f32 + 0.5) * NOTE_STEP;
            let place = Rect::from_center_size(egui::pos2(area.center().x, middle), size);
            card(ui, place, 10);
            let at = place.center() - galley.size() / 2.0;
            ui.painter().galley(at, galley, palette.text);
        }
    }

    /// The player at the bottom, when it does not come over anything above.
    pub(super) fn player(&self, ui: &Ui, above: f32) -> Vec<(Rect, Action)> {
        let area = ui.ctx().content_rect();
        let palette = wiz_ui::palette(ui.ctx());
        let size = vec2(PLAYER.x.min(area.width() - 32.0), PLAYER.y);
        // One row is free for the keyboard language.
        let bottom = area.bottom() - EDGE - BUTTON - 12.0;
        let place = Rect::from_min_size(
            egui::pos2(area.center().x - size.x / 2.0, bottom - size.y),
            size,
        );
        let Some(song) = self.news.song.as_ref().filter(|_| place.top() >= above) else {
            return Vec::new();
        };
        card(ui, place, 12);
        let mut right = place.right() - 12.0;
        let mut places = Vec::new();
        for press in self.news.presses().into_iter().rev() {
            let at = egui::pos2(right - BUTTON / 2.0, place.center().y);
            let button = Rect::from_center_size(at, vec2(BUTTON, BUTTON));
            let color = self.ground(ui, button, Action::Song(press));
            let icon = match press {
                Press::Before => Icon::Back,
                Press::Toggle if song.plays => Icon::Pause,
                Press::Toggle => Icon::Play,
                Press::After => Icon::Forward,
            };
            let inside = Rect::from_center_size(at, egui::Vec2::splat(wiz_ui::icons::SIZE));
            wiz_ui::icons::paint(ui.painter(), inside, icon, color, color);
            places.push((button, Action::Song(press)));
            right = button.left() - 2.0;
        }
        let left = place.left() + 16.0;
        let line = |text: &str, size: f32, weight: f32, color: Color32| {
            let font = wiz_ui::fonts::font(ui.ctx(), size, weight);
            let job = LayoutJob::simple_singleline(text.to_owned(), font, color);
            short(ui, job, right - 8.0 - left)
        };
        let title = line(&song.title, 15.0, 600.0, palette.text);
        let artist =
            (!song.artist.is_empty()).then(|| line(&song.artist, 13.0, 450.0, palette.muted));
        let high = title.size().y + artist.as_ref().map_or(0.0, |line| line.size().y + 2.0);
        let mut top = place.center().y - high / 2.0;
        for galley in [Some(title), artist].into_iter().flatten() {
            let height = galley.size().y;
            ui.painter()
                .galley(egui::pos2(left, top), galley, palette.text);
            top += height + 2.0;
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(app: &str, count: u32, text: &str) -> Note {
        Note {
            app: app.into(),
            count,
            text: text.into(),
        }
    }

    #[test]
    fn what_does_not_fit_is_counted() {
        let notes: Vec<_> = (1..=5).map(|count| note("App", count, "")).collect();
        assert_eq!(split(&notes[..3], 200.0), (3, 0));
        assert_eq!(split(&notes, 200.0), (2, 3 + 4 + 5));
        assert_eq!(split(&notes, 90.0), (1, 2 + 3 + 4 + 5));
        assert_eq!(split(&notes, 45.0), (0, 15));
        assert_eq!(split(&notes[..1], 45.0), (1, 0));
        // Without any room nothing is drawn over the clock.
        for room in [39.0, 0.0, -50.0] {
            assert_eq!(split(&notes, room), (0, 0));
        }
        let most = vec![note("App", u32::MAX, ""); 5];
        assert_eq!(split(&most, 50.0), (0, u32::MAX));
        assert_eq!(split(&[], 200.0), (0, 0));
    }

    #[test]
    fn an_app_shows_its_text_only_when_it_came_along() {
        let own = |app: &str, text: &str| (app.to_owned(), text.to_owned());
        assert_eq!(words(&note("Mail", 1, "")), own("Mail", "1 new"));
        assert_eq!(words(&note("Mail", 2, "")), own("Mail", "2 new"));
        assert_eq!(words(&note("Mail", 1, "Hi")), own("Mail", "Hi"));
        assert_eq!(words(&note("Mail", 2, "Hi")), own("Mail (2)", "Hi"));
    }
}
