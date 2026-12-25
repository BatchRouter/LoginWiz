//! The desktops that can be started, from the files that they install.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// The first folder that has a file wins.
const FOLDERS: [&str; 2] = ["/usr/local/share", "/usr/share"];
/// Starts the older kind of desktop together with its screen server.
const X11: &str = "startx";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Wayland,
    X11,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desktop {
    /// The name of its file, which stays the same in every language.
    pub key: String,
    pub name: String,
    pub command: Vec<String>,
    pub environment: Vec<String>,
}

pub fn all() -> Vec<Desktop> {
    let folders: Vec<_> = FOLDERS.iter().map(PathBuf::from).collect();
    find(&folders, &program)
}

/// Whether a program with this name can be started.
fn program(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    let runs = |path: &Path| {
        fs::metadata(path).is_ok_and(|about| about.is_file() && about.permissions().mode() & 1 != 0)
    };
    if name.contains('/') {
        return runs(Path::new(name));
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths).any(|folder| runs(&folder.join(name)))
}

fn find(folders: &[PathBuf], there: &dyn Fn(&str) -> bool) -> Vec<Desktop> {
    let mut found = BTreeMap::new();
    for (kind, inside) in [
        (Kind::Wayland, "wayland-sessions"),
        (Kind::X11, "xsessions"),
    ] {
        if kind == Kind::X11 && !there(X11) {
            continue;
        }
        for folder in folders {
            let Ok(files) = fs::read_dir(folder.join(inside)) else {
                continue;
            };
            for path in files.flatten().map(|file| file.path()) {
                let name = path.file_stem().and_then(|name| name.to_str());
                let (Some(name), Some("desktop")) =
                    (name, path.extension().and_then(|end| end.to_str()))
                else {
                    continue;
                };
                let key = (kind, name.to_owned());
                if found.contains_key(&key) {
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap_or_default();
                found.insert(key, read(kind, name, &text, there));
            }
        }
    }
    let mut all: Vec<_> = found.into_values().flatten().collect();
    // Two kinds of one desktop often have the same name.
    let names: Vec<_> = all.iter().map(|desktop| desktop.name.clone()).collect();
    for desktop in &mut all {
        let same = names.iter().filter(|name| **name == desktop.name).count();
        if same > 1 && desktop.key.starts_with("x11/") {
            desktop.name.push_str(" (X11)");
        }
    }
    all.sort_by_key(|desktop| (desktop.name.to_lowercase(), desktop.key.clone()));
    all
}

/// Nothing when the file says that it is hidden, or its program is missing.
fn read(kind: Kind, file: &str, text: &str, there: &dyn Fn(&str) -> bool) -> Option<Desktop> {
    let mut values = BTreeMap::new();
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == "[Desktop Entry]")?;
    for line in lines.take_while(|line| !line.starts_with('[')) {
        if let Some((key, value)) = line.split_once('=') {
            values.entry(key.trim()).or_insert(value.trim());
        }
    }
    let value = |key| values.get(key).copied().unwrap_or_default();
    if value("Hidden") == "true" || value("NoDisplay") == "true" {
        return None;
    }
    let needs = value("TryExec");
    if !needs.is_empty() && !there(needs) {
        return None;
    }
    let mut command = words(value("Exec"))?;
    if !there(command.first()?) {
        return None;
    }
    let (sort, before) = match kind {
        Kind::Wayland => ("wayland", None),
        Kind::X11 => ("x11", Some([X11, "/usr/bin/env"])),
    };
    if let Some(before) = before {
        command.splice(0..0, before.map(String::from));
    }
    let own = value("DesktopNames").trim_matches(';').replace(';', ":");
    let current = if own.is_empty() { file } else { &own };
    let name = match value("Name") {
        "" => file,
        name => name,
    };
    Some(Desktop {
        key: format!("{sort}/{file}"),
        name: name.to_owned(),
        command,
        environment: vec![
            format!("XDG_SESSION_TYPE={sort}"),
            format!("XDG_SESSION_DESKTOP={file}"),
            format!("XDG_CURRENT_DESKTOP={current}"),
            format!("DESKTOP_SESSION={file}"),
        ],
    })
}

/// Splits a command as the rules for these files say. Nothing when a quote
/// does not end.
fn words(line: &str) -> Option<Vec<String>> {
    let mut all = Vec::new();
    let mut word = None::<String>;
    let mut quoted = false;
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().push(letters.next()?),
            // A place for files or web addresses, which there are none of.
            '%' => {
                if letters.next() == Some('%') {
                    word.get_or_insert_default().push('%');
                }
            }
            ' ' | '\t' if !quoted => all.extend(word.take()),
            _ => word.get_or_insert_default().push(letter),
        }
    }
    all.extend(word);
    (!quoted && !all.is_empty()).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_split_into_words() {
        let split = |line: &str| words(line).unwrap_or_default().join("|");
        assert_eq!(
            split("wiz-windows -- shellwiz --session"),
            "wiz-windows|--|shellwiz|--session"
        );
        assert_eq!(split(r#"sh -c "a \"b\" \\c" %U"#), r#"sh|-c|a "b" \c"#);
        assert_eq!(split("a 100%% %f"), "a|100%");
        assert_eq!((words(""), words("a \"b")), (None, None));
    }

    #[test]
    fn a_file_becomes_a_desktop() {
        let text = "# x\n[Desktop Entry]\nName=Plasma\nName[sv]=P\nExec=plasma --x\nDesktopNames=KDE;Wiz;\n[Other]\nHidden=true\n";
        let desktop = read(Kind::Wayland, "plasma", text, &|_| true).unwrap();
        assert_eq!(
            (&*desktop.key, &*desktop.name),
            ("wayland/plasma", "Plasma")
        );
        assert_eq!(desktop.command, ["plasma", "--x"]);
        assert!(
            desktop
                .environment
                .contains(&"XDG_CURRENT_DESKTOP=KDE:Wiz".into())
        );
        let old = read(Kind::X11, "plasma", text, &|_| true).unwrap();
        assert_eq!(old.command, ["startx", "/usr/bin/env", "plasma", "--x"]);
        assert!(old.environment.contains(&"XDG_SESSION_TYPE=x11".into()));
    }

    #[test]
    fn what_cannot_start_is_not_offered() {
        let file = |more: &str| format!("[Desktop Entry]\nName=A\nExec=a\n{more}");
        let read = |text: &str, there: &dyn Fn(&str) -> bool| read(Kind::Wayland, "a", text, there);
        assert!(read(&file(""), &|_| true).is_some());
        assert!(read(&file(""), &|_| false).is_none());
        assert!(read(&file("TryExec=b"), &|name| name == "a").is_none());
        assert!(read(&file("Hidden=true"), &|_| true).is_none());
        assert!(read(&file("NoDisplay=true"), &|_| true).is_none());
        assert!(read("", &|_| true).is_none());
        assert!(read("[Desktop Entry]\nName=A", &|_| true).is_none());
    }

    #[test]
    fn the_first_folder_wins_and_same_names_are_told_apart() {
        let root = std::env::temp_dir().join(format!("wiz-desktops-{}", std::process::id()));
        let put = |path: &str, name: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("[Desktop Entry]\nName={name}\nExec=a\n")).unwrap();
        };
        put("one/wayland-sessions/a.desktop", "Mine");
        put("two/wayland-sessions/a.desktop", "Theirs");
        put("two/wayland-sessions/b.desktop", "Same");
        put("two/wayland-sessions/b.txt", "Nothing");
        put("two/xsessions/b.desktop", "Same");
        let folders = ["one", "two", "three"].map(|name| root.join(name));
        let names = |there: &dyn Fn(&str) -> bool| {
            let all = find(&folders, there);
            all.into_iter().map(|own| own.name).collect::<Vec<_>>()
        };
        let all = names(&|_| true);
        let without = names(&|name| name != X11);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(all, ["Mine", "Same", "Same (X11)"]);
        assert_eq!(without, ["Mine", "Same"]);
    }
}
