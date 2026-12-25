//! The talk with greetd, the service that checks the person and opens their
//! desktop. Its protocol is described in `man greetd-ipc`.
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use serde::{Deserialize, Serialize};
use wiz_login::{
    asking::{Answers, Heard, Kind, Teller, clean},
    secret::Secret,
};
use zeroize::Zeroizing;

/// Where greetd says its socket is.
pub const SOCKET: &str = "GREETD_SOCK";
/// No answer of greetd is longer.
const MOST: usize = 64 * 1024;
/// More than the longest answer of a person, when every letter is escaped.
const ROOM: usize = 8 * 1024;
/// Something says one thing after the other and never comes to an end.
const TOO_MUCH_TALK: usize = 100;
const BROKEN: &str = "Signing in does not work right now.";

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request<'a> {
    CreateSession {
        username: &'a str,
    },
    PostAuthMessageResponse {
        #[serde(skip_serializing_if = "Option::is_none")]
        response: Option<&'a str>,
    },
    StartSession {
        cmd: &'a [String],
        env: &'a [String],
    },
    CancelSession,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Response {
    Success,
    Error {
        error_type: Trouble,
        description: String,
    },
    AuthMessage {
        auth_message_type: Style,
        auth_message: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Trouble {
    /// The answers were wrong.
    AuthError,
    /// Anything else, also what a newer greetd may say.
    #[serde(other)]
    Error,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Style {
    Visible,
    Secret,
    Info,
    Error,
}

impl Style {
    fn kind(self) -> Kind {
        match self {
            Self::Visible => Kind::Shown,
            Self::Secret => Kind::Hidden,
            Self::Info => Kind::Note,
            Self::Error => Kind::Wrong,
        }
    }
}

/// The length and the text of a request, in memory that is wiped.
fn frame(request: &Request) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut text = Zeroizing::new(Vec::with_capacity(ROOM));
    text.extend([0; 4]);
    serde_json::to_writer(&mut *text, request)?;
    let length = u32::try_from(text.len() - 4).map_err(io::Error::other)?;
    text[..4].copy_from_slice(&length.to_ne_bytes());
    Ok(text)
}

fn hear(stream: &mut impl Read) -> io::Result<Response> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > MOST {
        return Err(io::Error::other("greetd says too much at once"));
    }
    let mut text = vec![0; length];
    stream.read_exact(&mut text)?;
    Ok(serde_json::from_slice(&text)?)
}

fn ask(stream: &mut (impl Read + Write), request: &Request) -> io::Result<Response> {
    stream.write_all(&frame(request)?)?;
    hear(stream)
}

/// The connection to greetd. It knows one session at a time.
#[derive(Clone)]
pub struct Greetd(Arc<Mutex<UnixStream>>);

impl Greetd {
    /// Whatever a screen before this one has begun is forgotten. greetd keeps it
    /// when that screen broke, and would refuse the next person.
    pub fn connect() -> io::Result<Self> {
        let missing = || io::Error::other("greetd did not start this program");
        let path = PathBuf::from(std::env::var_os(SOCKET).ok_or_else(missing)?);
        let mut stream = UnixStream::connect(path)?;
        cancel(&mut stream)?;
        Ok(Self::new(stream))
    }

    fn new(stream: UnixStream) -> Self {
        Self(Arc::new(Mutex::new(stream)))
    }

    /// A connection that nobody answers.
    #[cfg(test)]
    pub fn nobody() -> Self {
        Self::new(UnixStream::pair().unwrap().0)
    }

    /// Starts to ask this person. Without one, the name is asked first.
    pub fn sign_in(&self, login: Option<String>, teller: Teller) -> io::Result<Try> {
        let (answers, given) = channel();
        let own = self.clone();
        thread::Builder::new().spawn(move || {
            // The try before this one has to be over.
            let mut stream = own.0.lock().unwrap_or_else(PoisonError::into_inner);
            let right = talk(&mut *stream, login, &given, &teller).unwrap_or_else(|error| {
                eprintln!("greetd cannot be asked: {error}");
                teller.tell(Heard::Said(Kind::Wrong, BROKEN.into()));
                false
            });
            drop(stream);
            teller.tell(Heard::Ended(right));
        })?;
        Ok(Try { answers })
    }

    /// Forgets a person who was the right one, when nothing can be opened.
    pub fn give_up(&self) {
        let mut stream = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = cancel(&mut *stream) {
            eprintln!("greetd cannot be asked: {error}");
        }
    }

    /// Opens the desktop of the person who was the right one. It appears as
    /// soon as this program has ended.
    pub fn start(&self, command: &[String], environment: &[String]) -> io::Result<()> {
        let mut stream = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let command: Vec<_> = command.iter().map(|word| quoted(word)).collect();
        let request = Request::StartSession {
            cmd: &command,
            env: environment,
        };
        match ask(&mut *stream, &request)? {
            Response::Success => Ok(()),
            other => {
                let _ = ask(&mut *stream, &Request::CancelSession);
                Err(io::Error::other(format!("{other:?}")))
            }
        }
    }
}

/// greetd puts the words of a command together and gives them to a shell. One
/// with a space or a sign that means something there needs quotes.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Ends the session that greetd has begun. It answers with an error when there
/// is none, which changes nothing.
fn cancel(stream: &mut (impl Read + Write)) -> io::Result<()> {
    ask(stream, &Request::CancelSession).map(|_| ())
}

/// Goes through one try. True only when greetd says that it went well.
fn talk(
    stream: &mut (impl Read + Write),
    login: Option<String>,
    given: &Receiver<Given>,
    teller: &Teller,
) -> io::Result<bool> {
    let login = match login {
        Some(login) => login,
        None => {
            teller.tell(Heard::Said(Kind::Shown, "Name".into()));
            // Nothing began yet, so there is nothing to cancel.
            let Ok(name) = given.recv() else {
                return Ok(false);
            };
            let name = String::from_utf8_lossy(&name).trim().to_owned();
            let text = format!("Signing in as {}", clean(&name));
            teller.tell(Heard::Said(Kind::Note, text));
            name
        }
    };
    let mut response = ask(stream, &Request::CreateSession { username: &login })?;
    for _ in 0..TOO_MUCH_TALK {
        response = match response {
            Response::Success => return Ok(true),
            Response::Error {
                error_type,
                description,
            } => {
                eprintln!("greetd refused: {}", clean(&description));
                if error_type != Trouble::AuthError {
                    teller.tell(Heard::Said(Kind::Wrong, BROKEN.into()));
                }
                cancel(stream)?;
                return Ok(false);
            }
            Response::AuthMessage {
                auth_message_type,
                auth_message,
            } => {
                let kind = auth_message_type.kind();
                teller.tell(Heard::Said(kind, clean(&auth_message)));
                if !kind.asks() {
                    let request = Request::PostAuthMessageResponse { response: None };
                    ask(stream, &request)?
                } else if let Ok(answer) = given.recv() {
                    let text = std::str::from_utf8(&answer).map_err(io::Error::other)?;
                    let request = Request::PostAuthMessageResponse {
                        response: Some(text),
                    };
                    ask(stream, &request)?
                } else {
                    // Somebody else was chosen.
                    cancel(stream)?;
                    return Ok(false);
                }
            }
        };
    }
    cancel(stream)?;
    Err(io::Error::other("the questions do not end"))
}

type Given = Zeroizing<Vec<u8>>;

/// One try to sign in.
pub struct Try {
    answers: Sender<Given>,
}

impl Answers for Try {
    fn answer(&mut self, secret: &Secret) -> io::Result<()> {
        let answer = Zeroizing::new(secret.bytes().to_vec());
        self.answers
            .send(answer)
            .map_err(|_| io::Error::other("nobody waits for an answer"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use wiz_login::asking::{Channel, channel};

    /// Says these answers one after the other, and returns what it was asked.
    fn pretend(answers: Vec<Value>) -> (Greetd, thread::JoinHandle<Vec<Value>>) {
        let (own, mut other) = UnixStream::pair().unwrap();
        let asked = thread::spawn(move || {
            let mut asked = Vec::new();
            let mut answers = answers.into_iter();
            loop {
                let mut length = [0; 4];
                if other.read_exact(&mut length).is_err() {
                    return asked;
                }
                let mut text = vec![0; u32::from_ne_bytes(length) as usize];
                other.read_exact(&mut text).unwrap();
                asked.push(serde_json::from_slice(&text).unwrap());
                let Some(answer) = answers.next() else {
                    return asked;
                };
                let answer = answer.to_string();
                let length = (answer.len() as u32).to_ne_bytes();
                other.write_all(&length).unwrap();
                other.write_all(answer.as_bytes()).unwrap();
            }
        });
        (Greetd::new(own), asked)
    }

    fn password() -> Value {
        json!({"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "})
    }

    fn wrong() -> Value {
        json!({"type": "error", "error_type": "auth_error", "description": "no"})
    }

    fn well() -> Value {
        json!({"type": "success"})
    }

    fn sign_in(greetd: &Greetd, login: Option<&str>) -> (Try, Channel<(u64, Heard)>) {
        let (sender, heard) = channel();
        let teller = Teller::new(sender, 3);
        let attempt = greetd.sign_in(login.map(Into::into), teller).unwrap();
        (attempt, heard)
    }

    fn answer(attempt: &mut Try, text: &str) {
        let mut secret = Secret::new();
        secret.push(text);
        attempt.answer(&secret).unwrap();
    }

    fn next(heard: &Channel<(u64, Heard)>) -> Heard {
        heard.recv().unwrap().1
    }

    #[test]
    fn the_right_password_opens_the_chosen_desktop() {
        let (greetd, asked) = pretend(vec![password(), well(), well()]);
        let (mut attempt, heard) = sign_in(&greetd, Some("ada"));
        assert_eq!(next(&heard), Heard::Said(Kind::Hidden, "Password:".into()));
        answer(&mut attempt, "sé\"same\\");
        assert_eq!(next(&heard), Heard::Ended(true));
        let command = ["wiz-windows".to_owned(), "--".into()];
        greetd.start(&command, &["A=b".into()]).unwrap();
        drop((greetd, attempt));
        assert_eq!(
            asked.join().unwrap(),
            [
                json!({"type": "create_session", "username": "ada"}),
                json!({"type": "post_auth_message_response", "response": "sé\"same\\"}),
                json!({"type": "start_session", "cmd": ["wiz-windows", "--"], "env": ["A=b"]}),
            ]
        );
    }

    #[test]
    fn a_wrong_password_does_not_open_and_ends_the_try() {
        let (greetd, asked) = pretend(vec![password(), wrong(), well()]);
        let (mut attempt, heard) = sign_in(&greetd, Some("ada"));
        next(&heard);
        answer(&mut attempt, "x");
        assert_eq!(next(&heard), Heard::Ended(false));
        drop((greetd, attempt));
        let asked = asked.join().unwrap();
        assert_eq!(asked.last().unwrap(), &json!({"type": "cancel_session"}));
    }

    #[test]
    fn another_person_can_be_asked_while_one_is_waited_for() {
        let answers = vec![password(), well(), password(), well()];
        let (greetd, asked) = pretend(answers);
        let (attempt, heard) = sign_in(&greetd, Some("ada"));
        next(&heard);
        drop(attempt);
        let (mut attempt, second) = sign_in(&greetd, Some("grace"));
        assert_eq!(next(&heard), Heard::Ended(false));
        next(&second);
        answer(&mut attempt, "y");
        assert_eq!(next(&second), Heard::Ended(true));
        drop((greetd, attempt));
        let asked = asked.join().unwrap();
        let kinds: Vec<_> = asked
            .iter()
            .map(|own| own["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            [
                "create_session",
                "cancel_session",
                "create_session",
                "post_auth_message_response"
            ]
        );
        assert_eq!(asked[2]["username"], "grace");
    }

    #[test]
    fn a_name_that_is_not_in_the_list_is_asked_for() {
        let (greetd, asked) = pretend(vec![well()]);
        let (mut attempt, heard) = sign_in(&greetd, None);
        assert_eq!(next(&heard), Heard::Said(Kind::Shown, "Name".into()));
        answer(&mut attempt, " ada ");
        assert!(matches!(next(&heard), Heard::Said(Kind::Note, _)));
        assert_eq!(next(&heard), Heard::Ended(true));
        drop((greetd, attempt));
        assert_eq!(asked.join().unwrap()[0]["username"], "ada");
    }

    #[test]
    fn a_hint_is_shown_and_answered_with_nothing() {
        let hint = json!({"type": "auth_message", "auth_message_type": "info", "auth_message": "Touch the key"});
        let (greetd, asked) = pretend(vec![hint, well()]);
        let (attempt, heard) = sign_in(&greetd, Some("ada"));
        assert_eq!(
            next(&heard),
            Heard::Said(Kind::Note, "Touch the key".into())
        );
        assert_eq!(next(&heard), Heard::Ended(true));
        drop((greetd, attempt));
        let answer = json!({"type": "post_auth_message_response"});
        assert_eq!(asked.join().unwrap()[1], answer);
    }

    #[test]
    fn nothing_but_a_success_opens() {
        let strange = [
            json!({"type": "error", "error_type": "error", "description": "x"}),
            json!({"type": "error", "error_type": "brand_new", "description": "x"}),
            json!({"type": "welcome"}),
            json!("success"),
            json!({}),
        ];
        for answer in strange {
            let (greetd, _asked) = pretend(vec![answer.clone(), well()]);
            let (_attempt, heard) = sign_in(&greetd, Some("ada"));
            assert_eq!(next(&heard), Heard::Said(Kind::Wrong, BROKEN.into()));
            assert_eq!(next(&heard), Heard::Ended(false), "{answer}");
        }
    }

    #[test]
    fn a_shell_gets_every_word_as_it_is() {
        for plain in ["wiz-windows", "--", "/usr/bin/env", "A=b"] {
            assert_eq!(quoted(plain), plain);
        }
        for word in ["", "a b", "it's", "$HOME", "a;b", "~", "*", "\\", "'"] {
            let line = format!("printf %s {}", quoted(word));
            let shell = std::process::Command::new("/bin/sh")
                .args(["-c", &line])
                .output();
            assert_eq!(shell.unwrap().stdout, word.as_bytes(), "{word}");
        }
    }

    #[test]
    fn a_length_that_cannot_be_right_is_refused() {
        let mut bytes = u32::MAX.to_ne_bytes().to_vec();
        bytes.extend(b"{}");
        assert!(hear(&mut bytes.as_slice()).is_err());
    }
}
