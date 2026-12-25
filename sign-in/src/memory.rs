//! Who signed in last, and into which desktop.
use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

/// Made by the package, for the account that greetd runs this program with.
/// Without it nobody is remembered.
const FOLDER: &str = "/var/lib/wiz-greeter";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Memory {
    pub login: String,
    pub desktop: String,
}

impl Memory {
    pub fn load() -> Self {
        Self::load_from(Path::new(FOLDER))
    }

    /// Losing this only costs a click, so nobody is kept out by an error.
    pub fn save(&self) {
        if let Err(error) = self.save_in(Path::new(FOLDER)) {
            eprintln!("The last person cannot be remembered: {error}");
        }
    }

    /// Anything that cannot be read counts as never having signed in.
    fn load_from(folder: &Path) -> Self {
        let text = fs::read(folder.join("last.json"));
        text.ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn save_in(&self, folder: &Path) -> io::Result<()> {
        let new = folder.join("last.new");
        fs::write(&new, serde_json::to_vec(self)?)?;
        fs::rename(new, folder.join("last.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_person_is_remembered() {
        let folder = std::env::temp_dir().join(format!("wiz-memory-{}", std::process::id()));
        let last = Memory {
            login: "ada".into(),
            desktop: "wayland/wiz".into(),
        };
        assert!(last.save_in(&folder).is_err());
        assert_eq!(Memory::load_from(&folder), Memory::default());
        fs::create_dir(&folder).unwrap();
        last.save_in(&folder).unwrap();
        let read = Memory::load_from(&folder);
        fs::write(folder.join("last.json"), "{").unwrap();
        let broken = Memory::load_from(&folder);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((read, broken), (last, Memory::default()));
    }
}
