//! The song that plays and what arrived while the screen was locked.
//!
//! The desktop knows both, and decides what may be seen here. This side only
//! listens on a socket, so without the desktop, or when it says something
//! strange, the screen works as if nothing had arrived.
use std::{
    io::{self, BufRead, BufReader, Read as _, Write as _},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

/// Letters of one text.
const LETTERS: usize = 120;
const NOTES: usize = 8;
/// Bytes from one state to the next.
const LONGEST: u64 = 16 * 1024;
/// Until the desktop is looked for again.
const AGAIN: Duration = Duration::from_secs(3);
/// A desktop that talks all the time gets this much rest after each state.
const REST: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub song: Option<Song>,
    /// The newest is first.
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub plays: bool,
    pub before: bool,
    pub toggle: bool,
    pub after: bool,
}

/// What one app has to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub app: String,
    pub count: u32,
    /// Empty when only the app may be seen.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Before,
    Toggle,
    After,
}

/// Where the desktop listens: `loginwiz/news` in the folder for running
/// programs, which only the person can open.
pub fn own() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    folder.is_absolute().then(|| folder.join("loginwiz/news"))
}

/// One line without anything that is no letter.
fn clean(text: &str) -> String {
    crate::asking::line(text, LETTERS)
}

impl News {
    /// Reads one state. It has a line for the song and for each app, with tabs
    /// between the parts, and `end` as the last line.
    fn read(from: &mut impl BufRead) -> io::Result<Self> {
        let mut from = from.take(LONGEST);
        let mut news = Self::default();
        let mut line = Vec::new();
        loop {
            line.clear();
            from.read_until(b'\n', &mut line)?;
            if line.pop() != Some(b'\n') {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if line == b"end" {
                return Ok(news);
            }
            news.add(&String::from_utf8_lossy(&line));
        }
    }

    /// A line that says something unknown is left out, so that the desktop can
    /// be newer than this program.
    fn add(&mut self, line: &str) {
        let mut parts = line.split('\t');
        let kind = parts.next();
        let mut part = || parts.next().unwrap_or_default();
        match kind {
            Some("song") => {
                let (can, title, artist) = (part(), clean(part()), clean(part()));
                self.song = (!title.is_empty()).then(|| Song {
                    title,
                    artist,
                    plays: can.contains('p'),
                    before: can.contains('b'),
                    toggle: can.contains('t'),
                    after: can.contains('a'),
                });
            }
            Some("note") if self.notes.len() < NOTES => {
                let (count, app, text) = (part(), clean(part()), clean(part()));
                if !app.is_empty() {
                    self.notes.push(Note {
                        app,
                        count: count.parse().unwrap_or(1).max(1),
                        text,
                    });
                }
            }
            _ => {}
        }
    }
}

/// The line to the desktop.
pub struct Wire(Arc<Mutex<Option<UnixStream>>>);

fn held(slot: &Mutex<Option<UnixStream>>) -> MutexGuard<'_, Option<UnixStream>> {
    slot.lock().unwrap_or_else(|error| error.into_inner())
}

impl Wire {
    /// Listens beside everything else, also when the desktop starts later or
    /// again. `tell` says whether somebody still wants to know.
    pub fn follow(
        place: PathBuf,
        tell: impl Fn(News) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let slot = Arc::new(Mutex::new(None));
        let own = slot.clone();
        thread::Builder::new().name("news".into()).spawn(move || {
            loop {
                if let Ok(stream) = UnixStream::connect(&place) {
                    // Whatever ends it, the next try is the answer.
                    let _ = listen(stream, &own, &tell);
                    *held(&own) = None;
                    if !tell(News::default()) {
                        return;
                    }
                }
                thread::sleep(AGAIN);
            }
        })?;
        Ok(Self(slot))
    }

    pub fn press(&self, press: Press) {
        let word: &[u8] = match press {
            Press::Before => b"before\n",
            Press::Toggle => b"toggle\n",
            Press::After => b"after\n",
        };
        if let Some(stream) = &mut *held(&self.0) {
            // A desktop that is gone is noticed by the one who listens.
            let _ = stream.write_all(word);
        }
    }
}

fn listen(
    stream: UnixStream,
    slot: &Mutex<Option<UnixStream>>,
    tell: &impl Fn(News) -> bool,
) -> io::Result<()> {
    let back = stream.try_clone()?;
    // A press never makes the screen wait.
    back.set_write_timeout(Some(REST))?;
    *held(slot) = Some(back);
    let mut from = BufReader::new(stream);
    while tell(News::read(&mut from)?) {
        thread::sleep(REST);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::net::UnixListener,
        sync::mpsc::{self, RecvTimeoutError},
    };

    const STATE: &str = "song\tpbta\tAnthem\tThe Loop\n\
        note\t2\tMail\tAda: Lunch?\n\
        note\t1\tCalendar\t\n\
        end\n";

    fn state() -> News {
        News {
            song: Some(Song {
                title: "Anthem".into(),
                artist: "The Loop".into(),
                plays: true,
                before: true,
                toggle: true,
                after: true,
            }),
            notes: vec![
                Note {
                    app: "Mail".into(),
                    count: 2,
                    text: "Ada: Lunch?".into(),
                },
                Note {
                    app: "Calendar".into(),
                    count: 1,
                    text: String::new(),
                },
            ],
        }
    }

    #[test]
    fn a_state_is_read_as_a_whole() {
        let twice = format!("{STATE}end\n");
        let mut from = twice.as_bytes();
        assert_eq!(News::read(&mut from).unwrap(), state());
        assert_eq!(News::read(&mut from).unwrap(), News::default());
        assert!(News::read(&mut from).is_err());
    }

    #[test]
    fn strange_lines_do_no_harm() {
        let read = |text: &[u8]| News::read(&mut { text });
        for none in [
            "\n",
            "song\n",
            "song\tp\t\tNobody\n",
            "note\t3\n",
            "new\t1\n",
        ] {
            let news = read(format!("{none}end\n").as_bytes()).unwrap();
            assert_eq!(news, News::default(), "{none:?}");
        }
        let long = "x".repeat(9000);
        let news = read(format!("song\t\t{long}\ta\u{7}b\u{1b}[31m\nend\n").as_bytes());
        let song = news.unwrap().song.unwrap();
        assert_eq!(song.title.len(), LETTERS);
        assert_eq!(song.artist, "a b [31m");
        assert!(!song.plays && !song.toggle);
        // Marks that turn the direction of the text cannot disguise a message.
        let news = read("note\t1\tMail\tA\u{202e}B\u{2066}C\nend\n".as_bytes()).unwrap();
        assert_eq!(news.notes[0].text, "A B C");
        // Counts that make no sense count as one, and only some apps are kept.
        let many = "note\t-7\tApp\tText\n".repeat(50) + "end\n";
        let news = read(many.as_bytes()).unwrap();
        assert_eq!((news.notes.len(), news.notes[0].count), (NOTES, 1));
        // Letters that are none, and a state without an end.
        assert!(read(b"note\t1\t\xff\xfe\t\x80\nend\n").is_ok());
        assert!(read(&vec![b'x'; 100_000]).is_err());
        assert!(read("note\t1\tA\n".repeat(9000).as_bytes()).is_err());
    }

    #[test]
    fn it_listens_again_after_the_desktop_was_gone() {
        let folder = std::env::temp_dir().join(format!("wiz-news-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let place = folder.join("news");
        let desktop = UnixListener::bind(&place).unwrap();
        let (tell, told) = mpsc::channel();
        let wire = Wire::follow(place, move |news| tell.send(news).is_ok()).unwrap();
        let wait = Duration::from_secs(10);

        let (mut one, _) = desktop.accept().unwrap();
        one.write_all(STATE.as_bytes()).unwrap();
        assert_eq!(told.recv_timeout(wait).unwrap(), state());
        wire.press(Press::Toggle);
        let mut said = String::new();
        BufReader::new(one.try_clone().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said, "toggle\n");
        drop(one);
        // What was there is gone with the desktop, and a press goes nowhere.
        assert_eq!(told.recv_timeout(wait).unwrap(), News::default());
        wire.press(Press::After);

        let (mut two, _) = desktop.accept().unwrap();
        two.write_all(STATE.as_bytes()).unwrap();
        assert_eq!(told.recv_timeout(wait).unwrap(), state());
        let quiet = told.recv_timeout(REST * 2);
        assert_eq!(quiet, Err(RecvTimeoutError::Timeout));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
