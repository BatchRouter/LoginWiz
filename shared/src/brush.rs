//! Turns the face into the pixels of one screen.
use egui::{Context, Pos2, RawInput, Rect, vec2};

use wiz_ui::raster::Raster;

use crate::{
    face::{Action, Face},
    ground::{Ground, HEIGHT, between},
};

pub struct Brush {
    context: Context,
    raster: Raster,
}

impl Brush {
    pub fn new() -> Self {
        let context = Context::default();
        wiz_ui::configure_product_local(&context, wiz_ui::Product::LoginWiz);
        Self {
            context,
            raster: Raster::default(),
        }
    }

    /// Fills all of `out`, which has four bytes for each of the `size` pixels.
    /// Returns where it can be clicked.
    pub fn draw(
        &mut self,
        face: &Face,
        ground: Option<&Ground>,
        size: [usize; 2],
        scale: f32,
        out: &mut [u8],
    ) -> Vec<(Rect, Action)> {
        let points = vec2(size[0] as f32, size[1] as f32) / scale;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(scale);
        let mut places = Vec::new();
        let output = self.context.run_ui(input, |ui| places = face.show(ui));
        self.raster.update(&output.textures_delta);
        let shapes = self.context.tessellate(output.shapes, scale);
        self.raster.draw(out, size, scale, &shapes);
        let palette = wiz_ui::palette(&self.context);
        match ground {
            Some(ground) => over(out, size, ground, palette.bg),
            None => under(out, size, [palette.panel, palette.bg]),
        }
        places
    }
}

/// Puts the colors, from the top one to the bottom one, behind the picture.
fn under(out: &mut [u8], [width, height]: [usize; 2], colors: [egui::Color32; 2]) {
    let [top, bottom] = colors.map(|color| [color.b(), color.g(), color.r()].map(f32::from));
    for (y, row) in out.chunks_mut(width.max(1) * 4).enumerate() {
        let part = y as f32 / height.max(1) as f32;
        let behind: [f32; 3] = std::array::from_fn(|i| top[i] + (bottom[i] - top[i]) * part);
        for pixel in row.as_chunks_mut::<4>().0 {
            behind_one(pixel, behind);
        }
    }
}

/// Puts the soft picture behind the letters.
fn over(out: &mut [u8], [width, height]: [usize; 2], ground: &Ground, color: egui::Color32) {
    let rows = ground.rows(width, color);
    for (y, row) in out.chunks_mut(width.max(1) * 4).enumerate() {
        let (above, part) = between(y, height, HEIGHT);
        let [above, below] = [&rows[above], &rows[(above + 1).min(HEIGHT - 1)]];
        for ((pixel, a), b) in row.as_chunks_mut::<4>().0.iter_mut().zip(above).zip(below) {
            behind_one(pixel, std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part));
        }
    }
}

fn behind_one(pixel: &mut [u8; 4], behind: [f32; 3]) {
    let rest = 1.0 - f32::from(pixel[3]) / 255.0;
    for i in 0..3 {
        // The half is what rounding adds. Nothing here is below zero.
        pixel[i] = (f32::from(pixel[i]) + behind[i] * rest + 0.5) as u8;
    }
    pixel[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::Mood;

    #[test]
    fn every_pixel_is_opaque_and_the_letters_are_there() {
        let mut brush = Brush::new();
        let mut face = Face {
            time: "21:59".into(),
            date: "Friday, 25 December".into(),
            name: "Ada Lovelace".into(),
            ..Face::default()
        };
        let mut shots = Vec::new();
        for mood in [Mood::Ready, Mood::Wrong("Not right".into())] {
            for letters in [0, 5] {
                face.mood = mood.clone();
                face.letters = letters;
                let mut out = vec![0; 640 * 480 * 4];
                brush.draw(&face, None, [640, 480], 1.0, &mut out);
                assert!(out.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
                assert!(!shots.contains(&out), "{mood:?} {letters}");
                shots.push(out);
            }
        }
    }

    #[test]
    fn the_brightest_picture_leaves_everything_readable() {
        let light = |color: [f32; 3]| {
            let [r, g, b] = color.map(|value| (value / 255.0).powf(2.2));
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let palette = wiz_ui::palette(&Brush::new().context);
        for picture in [0, 255] {
            let behind = Ground::plain(picture).rows(1, palette.bg)[0][0];
            let [b, g, r] = behind;
            let text = palette.text.to_array().map(f32::from);
            let [one, two] = [light([r, g, b]), light([text[0], text[1], text[2]])];
            let contrast = (one.max(two) + 0.05) / (one.min(two) + 0.05);
            assert!(contrast > 4.5, "{picture}: {contrast}");
        }
    }

    #[test]
    fn a_screen_without_a_size_does_no_harm() {
        for ground in [None, Some(&Ground::pretend())] {
            Brush::new().draw(&Face::default(), ground, [0, 0], 1.0, &mut []);
        }
    }

    fn news() -> crate::news::News {
        use crate::news::{News, Note, Song};
        let note = |app: &str, count, text: &str| Note {
            app: app.into(),
            count,
            text: text.into(),
        };
        let long = "Lunch at twelve, and then a very long walk around the lake with everybody";
        News {
            song: Some(Song {
                title: "A song with a title that is far too long for its place".into(),
                artist: "The Loop".into(),
                plays: true,
                before: true,
                toggle: true,
                after: true,
            }),
            notes: vec![
                note("Messages", 2, long),
                note("Calendar", 1, ""),
                note("Mail", 3, ""),
                note("Backup", 1, ""),
            ],
        }
    }

    #[test]
    fn news_fits_on_every_screen() {
        let face = Face {
            news: news(),
            ..Face::default()
        };
        let mut brush = Brush::new();
        for size in [[1, 1], [200, 100], [320, 1200], [1366, 768], [3000, 300]] {
            let mut out = vec![0; size[0] * size[1] * 4];
            let places = brush.draw(&face, None, size, 1.0, &mut out);
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32));
            assert!(places.iter().all(|(place, _)| screen.contains_rect(*place)));
            assert_eq!(places.len(), if size[1] > 700 { 3 } else { 0 }, "{size:?}");
        }
    }

    /// `cargo test -- --ignored picture` writes what the screen looks like.
    #[test]
    #[ignore = "makes pictures to look at"]
    fn picture() {
        let folder = std::env::var("PICTURES").unwrap_or_else(|_| "target".into());
        let face = |mood, letters| Face {
            time: "21:59".into(),
            date: "Friday, 25 December".into(),
            name: "Ada Lovelace".into(),
            letters,
            mood,
            caps: letters > 0,
            layout: "SE".into(),
            ..Face::default()
        };
        let shots = [
            ("ready", face(Mood::Ready, 0), 1.0),
            ("typing", face(Mood::Ready, 9), 1.0),
            ("ground", face(Mood::Ready, 9), 1.0),
            ("checking", face(Mood::Checking, 9), 2.0),
            (
                "wrong",
                face(Mood::Wrong("That was not right. Try again.".into()), 0),
                1.0,
            ),
            (
                "news",
                Face {
                    news: news(),
                    focus: Some(crate::face::Action::Song(crate::news::Press::Toggle)),
                    ..face(Mood::Ready, 0)
                },
                1.0,
            ),
            (
                "sign-in",
                Face {
                    people: true,
                    session: "ShellWiz".into(),
                    power: true,
                    caps: false,
                    layout: String::new(),
                    ..face(Mood::Ready, 9)
                },
                1.0,
            ),
        ];
        for (name, face, scale) in shots {
            let size = [1280, 720].map(|side| (side as f32 * scale) as usize);
            let mut out = vec![0; size[0] * size[1] * 4];
            let ground = ["ground", "news"].contains(&name).then(Ground::pretend);
            Brush::new().draw(&face, ground.as_ref(), size, scale, &mut out);
            let mut text = format!("P6 {} {} 255\n", size[0], size[1]).into_bytes();
            for pixel in out.as_chunks::<4>().0 {
                text.extend([pixel[2], pixel[1], pixel[0]]);
            }
            std::fs::write(format!("{folder}/{name}.ppm"), text).unwrap();
        }
    }
}
