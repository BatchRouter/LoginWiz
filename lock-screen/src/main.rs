//! The lock screen.
//!
//! The window manager hides everything until this program says that the person
//! is back. If the program ends in any other way, the screen stays locked and
//! the window manager starts it again.
//!
//! Passwords are checked by a second process of this program, so that nothing
//! PAM loads can touch the one that holds the lock.

#[cfg(target_os = "linux")]
mod asking;
#[cfg(target_os = "linux")]
mod check;

#[cfg(target_os = "linux")]
struct Lock;

#[cfg(target_os = "linux")]
impl wiz_login::screen::Host for Lock {
    fn dress(&self, face: &mut wiz_login::face::Face) {
        face.name = wiz_login::person::person().map_or_else(String::new, |person| person.name);
    }

    fn ground(&self) -> Option<std::path::PathBuf> {
        wiz_login::ground::own()
    }

    fn news(&self) -> Option<std::path::PathBuf> {
        wiz_login::news::own()
    }

    fn start(
        &mut self,
        teller: wiz_login::asking::Teller,
    ) -> std::io::Result<Box<dyn wiz_login::asking::Answers>> {
        Ok(Box::new(asking::Try::start(teller)?))
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    use wiz_login::screen::{Cover, run};

    wiz_login::secret::keep_out();
    let first = std::env::args_os().nth(1);
    if first.as_deref() == Some(asking::CHECK.as_ref()) {
        return check::run();
    }
    if first.is_some() {
        eprintln!("This program locks the screen. It takes no options.");
        return ExitCode::from(2);
    }
    match run(Cover::Lock, Box::new(Lock)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The lock screen ended: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This lock screen is only for Linux.");
}
