//! The words between a screen and whoever checks the person.
use std::io;

pub use smithay_client_toolkit::reexports::calloop::channel::{Channel, Sender, channel};

use crate::secret::Secret;

/// A text on the screen is not longer than this.
const LONGEST: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The answer may not be seen while it is typed.
    Hidden,
    Shown,
    Wrong,
    Note,
}

impl Kind {
    const ALL: [(Self, i32, &str); 4] = [
        (Self::Hidden, 1, "hidden"),
        (Self::Shown, 2, "shown"),
        (Self::Wrong, 3, "wrong"),
        (Self::Note, 4, "note"),
    ];

    pub fn from_pam(style: i32) -> Option<Self> {
        let mut all = Self::ALL.iter();
        all.find(|(_, own, _)| *own == style)
            .map(|(kind, ..)| *kind)
    }

    pub fn word(self) -> &'static str {
        let mut all = Self::ALL.iter();
        all.find(|(kind, ..)| *kind == self)
            .map_or("", |(.., word)| word)
    }

    pub fn asks(self) -> bool {
        matches!(self, Self::Hidden | Self::Shown)
    }
}

/// What came from one try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Said(Kind, String),
    /// True only when the person is the right one.
    Ended(bool),
}

/// Makes one short line without anything that is not a letter or a sign.
pub fn clean(text: &str) -> String {
    line(text, LONGEST)
}

/// [`clean`] with at most this many letters. Marks that turn the direction of
/// the text go too, for they can make it read as something else.
pub(crate) fn line(text: &str, longest: usize) -> String {
    let spaced = text.chars().map(|letter| {
        if letter.is_control() || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            ' '
        } else {
            letter
        }
    });
    let short: String = spaced.take(longest).collect();
    short.trim().to_owned()
}

/// Reads a line that starts with the word of a kind.
pub fn read(line: &str) -> Option<Heard> {
    let (word, text) = line.split_once(' ').unwrap_or((line, ""));
    let mut all = Kind::ALL.iter();
    let (kind, ..) = all.find(|(.., own)| *own == word)?;
    Some(Heard::Said(*kind, clean(text)))
}

/// Where the answers of one try go.
pub trait Answers {
    fn answer(&mut self, secret: &Secret) -> io::Result<()>;
}

/// Where everything that is heard goes, together with the number of its try.
#[derive(Clone)]
pub struct Teller {
    pub(crate) sender: Sender<(u64, Heard)>,
    pub(crate) number: u64,
}

impl Teller {
    pub fn new(sender: Sender<(u64, Heard)>, number: u64) -> Self {
        Self { sender, number }
    }

    pub fn tell(&self, heard: Heard) {
        // Nobody listens any more when the screen is gone.
        let _ = self.sender.send((self.number, heard));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_one_short_line() {
        assert_eq!(
            clean("  Touch\u{1b}[2J the\nkey \u{202e}"),
            "Touch [2J the key"
        );
        assert_eq!(clean(&"å".repeat(500)).chars().count(), LONGEST);
    }

    #[test]
    fn every_kind_is_written_and_read_alike() {
        for (kind, style, word) in Kind::ALL {
            assert_eq!(Kind::from_pam(style), Some(kind));
            let heard = read(&format!("{} a b", kind.word()));
            assert_eq!(heard, Some(Heard::Said(kind, "a b".into())), "{word}");
        }
        assert_eq!(read("open sesame"), None);
        assert_eq!(Kind::from_pam(0), None);
    }
}
