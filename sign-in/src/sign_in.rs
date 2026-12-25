//! Who signs in, and what happens then.
use std::{io, process::Command};

use wiz_login::{
    asking::{Answers, Teller},
    face::{Action, Face},
    screen::{Done, Host},
};

use crate::{
    desktops::{self, Desktop},
    greetd::Greetd,
    memory::Memory,
    people::{self, Person},
};

const NO_DESKTOP: &str = "There is no desktop to start.";

pub struct SignIn {
    greetd: Greetd,
    people: Vec<Person>,
    /// One more than there are people stands for a name that is typed.
    person: usize,
    desktops: Vec<Desktop>,
    desktop: usize,
}

impl SignIn {
    pub fn new() -> io::Result<Self> {
        let greetd = Greetd::connect()?;
        Ok(Self::with(
            greetd,
            people::all(),
            desktops::all(),
            &Memory::load(),
        ))
    }

    fn with(greetd: Greetd, people: Vec<Person>, desktops: Vec<Desktop>, before: &Memory) -> Self {
        let person = people.iter().position(|own| own.login == before.login);
        let desktop = desktops.iter().position(|own| own.key == before.desktop);
        Self {
            greetd,
            person: person.unwrap_or(0),
            people,
            desktop: desktop.unwrap_or(0),
            desktops,
        }
    }

    /// Nobody stands for a name that is typed.
    fn chosen(&self) -> Option<&Person> {
        self.people.get(self.person)
    }

    fn turn(&mut self, by: usize) -> Done {
        self.person = (self.person + by) % (self.people.len() + 1);
        Done::Again
    }
}

impl Host for SignIn {
    fn dress(&self, face: &mut Face) {
        let person = self.chosen();
        face.name = person.map_or_else(|| "Someone else".into(), |own| own.name.clone());
        face.people = !self.people.is_empty();
        let several = self.desktops.len() > 1;
        let desktop = self.desktops.get(self.desktop).filter(|_| several);
        face.session = desktop.map_or_else(String::new, |own| own.name.clone());
        face.power = true;
    }

    fn start(&mut self, teller: Teller) -> io::Result<Box<dyn Answers>> {
        let login = self.chosen().map(|person| person.login.clone());
        Ok(Box::new(self.greetd.sign_in(login, teller)?))
    }

    fn welcome(&mut self) -> Result<(), String> {
        let Some(desktop) = self.desktops.get(self.desktop) else {
            self.greetd.give_up();
            return Err(NO_DESKTOP.into());
        };
        let started = self.greetd.start(&desktop.command, &desktop.environment);
        started.map_err(|error| {
            eprintln!("The desktop does not start: {error}");
            format!("{} does not start.", desktop.name)
        })?;
        Memory {
            login: self
                .chosen()
                .map_or_else(String::new, |own| own.login.clone()),
            desktop: desktop.key.clone(),
        }
        .save();
        Ok(())
    }

    fn act(&mut self, action: Action) -> Done {
        match action {
            Action::PersonBefore => self.turn(self.people.len()),
            Action::PersonAfter => self.turn(1),
            Action::Session => {
                self.desktop = (self.desktop + 1) % self.desktops.len().max(1);
                Done::Nothing
            }
            Action::Sleep => power("suspend", "The computer can’t sleep right now."),
            Action::Restart => power("reboot", "The computer can’t restart right now."),
            Action::ShutDown => power("poweroff", "The computer can’t shut down right now."),
            // Nobody is signed in yet, so no desktop plays a song.
            Action::Song(_) => Done::Nothing,
        }
    }
}

/// The login service decides whether this is allowed. It says no while other
/// people are signed in.
fn power(what: &str, wrong: &str) -> Done {
    let asked = Command::new("systemctl")
        .args(["--no-ask-password", what])
        .status();
    match asked {
        Ok(status) if status.success() => Done::Nothing,
        _ => Done::Failed(wrong.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(people: &[&str], desktops: &[&str], before: &Memory) -> SignIn {
        let people = people.iter().map(|login| Person {
            login: login.to_string(),
            name: login.to_uppercase(),
        });
        let desktops = desktops.iter().map(|name| Desktop {
            key: format!("wayland/{name}"),
            name: name.to_string(),
            command: vec![name.to_string()],
            environment: Vec::new(),
        });
        let greetd = Greetd::nobody();
        SignIn::with(greetd, people.collect(), desktops.collect(), before)
    }

    fn face(host: &SignIn) -> Face {
        let mut face = Face::default();
        host.dress(&mut face);
        face
    }

    #[test]
    fn the_last_person_and_desktop_come_first() {
        let before = Memory {
            login: "grace".into(),
            desktop: "wayland/b".into(),
        };
        let shown = face(&host(&["ada", "grace"], &["a", "b"], &before));
        assert_eq!((&*shown.name, &*shown.session), ("GRACE", "b"));
        let gone = Memory {
            login: "bob".into(),
            desktop: "x".into(),
        };
        let shown = face(&host(&["ada", "grace"], &["a", "b"], &gone));
        assert_eq!((&*shown.name, &*shown.session), ("ADA", "a"));
    }

    #[test]
    fn every_person_and_a_typed_name_can_be_chosen() {
        let mut host = host(&["ada", "grace"], &["a"], &Memory::default());
        let mut names = Vec::new();
        for _ in 0..3 {
            assert!(matches!(host.act(Action::PersonAfter), Done::Again));
            names.push(face(&host).name);
        }
        assert_eq!(names, ["GRACE", "Someone else", "ADA"]);
        host.act(Action::PersonBefore);
        assert_eq!(face(&host).name, "Someone else");
        // One desktop is no choice.
        assert!(face(&host).session.is_empty());
    }

    #[test]
    fn a_computer_without_people_and_desktops_still_asks() {
        let mut host = host(&[], &[], &Memory::default());
        let shown = face(&host);
        assert_eq!((&*shown.name, shown.people), ("Someone else", false));
        host.act(Action::Session);
        assert_eq!(host.welcome(), Err(NO_DESKTOP.into()));
    }
}
