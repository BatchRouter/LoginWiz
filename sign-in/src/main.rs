//! The sign-in screen. greetd starts it, checks the person and opens the
//! desktop. This program only asks and shows.
#[cfg(target_os = "linux")]
mod desktops;
#[cfg(target_os = "linux")]
mod greetd;
#[cfg(target_os = "linux")]
mod memory;
#[cfg(target_os = "linux")]
mod people;
#[cfg(target_os = "linux")]
mod sign_in;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    use wiz_login::screen::{Cover, run};

    wiz_login::secret::keep_out();
    if std::env::args_os().len() > 1 {
        eprintln!("This program shows the sign-in screen. It takes no options.");
        return ExitCode::from(2);
    }
    let shown = sign_in::SignIn::new()
        .map_err(Into::into)
        .and_then(|host| run(Cover::Top, Box::new(host)));
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The sign-in screen ended: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This sign-in screen is only for Linux.");
}
