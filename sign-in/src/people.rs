//! The people who can sign in, from the list of accounts.
use std::{fs, path::Path};

use wiz_login::person::full_name;

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub login: String,
    pub name: String,
}

/// Accounts for people start here, when the system does not say it.
const FIRST: u32 = 1000;
const LAST: u32 = 60_000;

/// The people of this computer. Accounts from a company network are not in
/// this list. Their names can be typed.
pub fn all() -> Vec<Person> {
    let read = |path: &str| fs::read_to_string(Path::new(path)).unwrap_or_default();
    find(&read("/etc/passwd"), &read("/etc/login.defs"))
}

fn limit(rules: &str, name: &str, own: u32) -> u32 {
    let mut lines = rules.lines().map(str::split_whitespace);
    let value = lines.find_map(|mut words| {
        let same = words.next() == Some(name);
        same.then(|| words.next()?.parse().ok()).flatten()
    });
    value.unwrap_or(own)
}

fn find(accounts: &str, rules: &str) -> Vec<Person> {
    let people = limit(rules, "UID_MIN", FIRST)..=limit(rules, "UID_MAX", LAST);
    let mut all: Vec<_> = accounts
        .lines()
        .filter_map(|line| {
            let parts: Vec<_> = line.split(':').collect();
            let [login, _, number, _, about, _, shell] = parts[..] else {
                return None;
            };
            let real = people.contains(&number.parse().ok()?);
            let blocked = ["/nologin", "/false"]
                .iter()
                .any(|end| shell.ends_with(end));
            (real && !blocked && !login.is_empty()).then(|| Person {
                login: login.into(),
                name: full_name(about, login),
            })
        })
        .collect();
    all.sort_by_key(|person| person.name.to_lowercase());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNTS: &str = "root:x:0:0:root:/root:/bin/bash
mail:x:8:8:mail:/var/mail:/usr/sbin/nologin
grace:x:1001:1001:Grace Hopper,,,:/home/grace:/bin/bash
ada:x:1000:1000::/home/ada:/bin/zsh
robot:x:1002:1002::/home/robot:/bin/false
nobody:x:65534:65534:nobody:/:/usr/sbin/nologin
broken
";

    #[test]
    fn only_people_are_in_the_list() {
        let logins = |rules| {
            let all = find(ACCOUNTS, rules);
            all.into_iter().map(|own| own.login).collect::<Vec<_>>()
        };
        assert_eq!(logins(""), ["ada", "grace"]);
        assert_eq!(logins("# x\nUID_MIN\t\t 1001\nUID_MAX 1001\n"), ["grace"]);
        assert_eq!(logins("UID_MIN many\n"), ["ada", "grace"]);
        assert_eq!(find(ACCOUNTS, "")[1].name, "Grace Hopper");
    }
}
