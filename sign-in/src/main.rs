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
    let options: Vec<_> = std::env::args_os().skip(1).collect();
    if options == ["--forget"] {
        // Before the plain sign-in of greetd, which cannot do this itself.
        return match greetd::Greetd::connect() {
            Ok(_) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("greetd cannot be asked: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if !options.is_empty() {
        eprintln!("This program shows the sign-in screen. Its only option is --forget.");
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
