//! The soft picture behind everything, made from the background of the desktop.
//!
//! Another program makes it, because reading picture files is where mistakes
//! happen, and a mistake here would keep people out. This side reads plain
//! colors, and takes them only when there are exactly as many as there should be.
use std::{
    fs::OpenOptions,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Points from left to right.
pub const WIDTH: usize = 96;
/// Rows from top to bottom.
pub const HEIGHT: usize = 54;
/// Red, green and blue of every point.
const LENGTH: usize = WIDTH * HEIGHT * 3;
/// How much of the picture is left, so that everybody can read what is on it.
const STRENGTH: f32 = 0.3;

/// Where the person's own picture is: `loginwiz/ground` in the folder for
/// things that can be made again.
pub fn own() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).map(PathBuf::from);
    let cache = folder("XDG_CACHE_HOME")
        .filter(|path| path.is_absolute())
        .or_else(|| Some(folder("HOME")?.join(".cache")))?;
    Some(cache.join("loginwiz/ground"))
}

#[derive(Clone, PartialEq, Eq)]
pub struct Ground(Vec<[u8; 3]>);

impl Ground {
    /// Nothing that lies there can hold up the screen or fill the memory.
    pub fn read(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("it is no file"));
        }
        let mut all = Vec::with_capacity(LENGTH + 1);
        file.take(LENGTH as u64 + 1).read_to_end(&mut all)?;
        if all.len() != LENGTH {
            return Err(io::Error::other("it has the wrong length"));
        }
        Ok(Self(all.as_chunks().0.to_vec()))
    }

    #[cfg(test)]
    pub fn plain(value: u8) -> Self {
        Self(vec![[value; 3]; WIDTH * HEIGHT])
    }

    /// An evening sky with the sun in it, which is as bright as it gets.
    #[cfg(test)]
    pub fn pretend() -> Self {
        let point = |at: usize| {
            let [x, y] = [at % WIDTH, at / WIDTH].map(|side| side as f32);
            let part = y / HEIGHT as f32;
            let sun = (1.0 - (x - 70.0).hypot(y - 20.0) / 16.0).clamp(0.0, 1.0);
            [[40.0, 250.0], [70.0, 120.0], [160.0, 60.0]]
                .map(|[top, bottom]| top + (bottom - top) * part)
                .map(|value| (value + (255.0 - value) * sun) as u8)
        };
        Self((0..WIDTH * HEIGHT).map(point).collect())
    }

    /// The rows for a screen of this width, mixed with this color. Each has the
    /// blue, green and red of every pixel.
    pub(crate) fn rows(&self, width: usize, color: egui::Color32) -> Vec<Vec<[f32; 3]>> {
        let under = [color.b(), color.g(), color.r()].map(f32::from);
        let across: Vec<_> = (0..width).map(|x| between(x, width, WIDTH)).collect();
        let row = |points: &[[u8; 3]]| {
            let mix = |&(left, part): &(usize, f32)| {
                let [a, b] = [points[left], points[(left + 1).min(WIDTH - 1)]];
                std::array::from_fn(|i| {
                    let [a, b] = [a[2 - i], b[2 - i]].map(f32::from);
                    under[i] + (a + (b - a) * part - under[i]) * STRENGTH
                })
            };
            across.iter().map(mix).collect()
        };
        self.0.chunks(WIDTH).map(row).collect()
    }
}

/// The point before this pixel, and how far it is on the way to the next one.
pub(crate) fn between(at: usize, length: usize, points: usize) -> (usize, f32) {
    let place = (at as f32 + 0.5) / length.max(1) as f32 * points as f32 - 0.5;
    let place = place.clamp(0.0, (points - 1) as f32);
    (place as usize, place.fract())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_of_the_right_length_is_taken() {
        let folder = std::env::temp_dir().join(format!("wiz-ground-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("ground");
        let read = |length| {
            std::fs::write(&path, vec![7; length]).unwrap();
            Ground::read(&path).is_ok()
        };
        assert!(read(LENGTH));
        assert!(!read(0) && !read(LENGTH - 1) && !read(LENGTH + 1));
        // Neither may make the screen wait.
        assert!(Ground::read(&folder).is_err());
        let pipe = folder.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert!(Ground::read(&pipe).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn every_pixel_lies_between_two_points() {
        // As many pixels as points: each has its own.
        for at in 0..96 {
            assert_eq!(between(at, 96, 96), (at, 0.0));
        }
        // More pixels than points: both ends reach the edge.
        assert_eq!(between(0, 1920, 96), (0, 0.0));
        assert_eq!(between(1919, 1920, 96), (95, 0.0));
        assert_eq!(between(20, 1920, 96), (0, 0.525));
        for length in [0, 1, 7] {
            assert!(between(length, length, 96).0 < 96);
        }
    }
}
