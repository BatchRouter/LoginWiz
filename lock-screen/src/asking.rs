//! The talk between the lock screen and the process that asks PAM.
use std::{
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    process::{ChildStdin, Command, Stdio},
    thread,
};

use wiz_login::{
    asking::{Answers, Heard, Teller, read},
    secret::Secret,
};

/// Starts this program as the one that asks.
pub const CHECK: &str = "--check";
/// The exit status when the answers were wrong.
pub const REFUSED: u8 = 1;
/// Nobody has this much to say during one try.
const MOST: u64 = 64 * 1024;

/// One try to unlock.
pub struct Try {
    answers: ChildStdin,
}

impl Try {
    pub fn start(teller: Teller) -> io::Result<Self> {
        let mut command = Command::new("/proc/self/exe");
        command.arg(CHECK);
        Self::run(command, teller)
    }

    fn run(mut command: Command, teller: Teller) -> io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let missing = || io::Error::other("the check has no pipe");
        let answers = child.stdin.take().ok_or_else(missing)?;
        let said = child.stdout.take().ok_or_else(missing)?;
        thread::spawn(move || {
            for line in BufReader::new(said.take(MOST)).split(b'\n') {
                let Ok(line) = line else { break };
                if let Some(heard) = read(&String::from_utf8_lossy(&line)) {
                    teller.tell(heard);
                }
            }
            let right = child.wait().is_ok_and(|status| status.success());
            teller.tell(Heard::Ended(right));
        });
        Ok(Self { answers })
    }
}

impl Answers for Try {
    fn answer(&mut self, secret: &Secret) -> io::Result<()> {
        self.answers.write_all(secret.bytes())?;
        self.answers.write_all(b"\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiz_login::asking::{Channel, Kind, channel};

    fn hear(channel: &Channel<(u64, Heard)>) -> Heard {
        let (number, heard) = channel.recv().unwrap();
        assert_eq!(number, 7);
        heard
    }

    fn pretend(script: &str) -> (Try, Channel<(u64, Heard)>) {
        let (sender, channel) = channel();
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        (Try::run(command, Teller::new(sender, 7)).unwrap(), channel)
    }

    #[test]
    fn a_question_is_answered_and_the_right_answer_opens() {
        let script = "echo 'hidden Password: '; read -r line; [ \"$line\" = 'sésame ouvre' ]";
        for (answer, right) in [("sésame ouvre", true), ("sesame", false)] {
            let (mut attempt, channel) = pretend(script);
            assert_eq!(
                hear(&channel),
                Heard::Said(Kind::Hidden, "Password:".into())
            );
            let mut secret = Secret::new();
            secret.push(answer);
            attempt.answer(&secret).unwrap();
            assert_eq!(hear(&channel), Heard::Ended(right));
        }
    }

    #[test]
    fn only_the_exit_status_opens() {
        for script in ["echo ok; echo 'ended true'; exit 1", "kill -9 $$", "exit 2"] {
            let (_attempt, channel) = pretend(script);
            assert_eq!(hear(&channel), Heard::Ended(false), "{script}");
        }
    }
}
