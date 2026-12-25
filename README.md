<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">LoginWiz</h1>
<p align="center">One lock screen and sign-in for your computer, in the look of your desktop.</p>

LoginWiz is at its start. There is no download yet, and nobody outside the project has reviewed it. Do not rely on it to protect a computer.

![The lock screen with a time, a name and a password that is being typed](docs/lock-screen.png)

## What works

| | Lock screen | Sign-in screen | Security keys |
| --- | --- | --- | --- |
| Linux | Works in the ShellWiz session on Wayland | Planned | Planned |
| Windows | Planned as a sign-in method on the screen of Windows | Same as the lock screen | Planned |
| macOS | To be found out | Planned | To be found out |

Each system allows something else. [The plan](docs/plan.md) says what, and in which order the parts come.

## Quick start

There is one program so far, `wiz-lock`, the lock screen for Linux. [ShellWiz](https://github.com/BatchRouter/ShellWiz) starts it in its own Wayland session once you turn it on under Settings, Lock screen.

Other Wayland desktops that know `ext-session-lock-v1` should work too, but we have not tried them.

To try it by hand, use a test account or a virtual computer. Copy the rules for the password check to their place:

```sh
sudo install -m 644 packaging/linux/wiz-lock.pam /etc/pam.d/wiz-lock
```

Without this file most systems refuse every password, and the screen stays locked. Then start `wiz-lock` in a Wayland session and type your password to get back.

## Features

### The screen stays locked when something goes wrong

The window manager hides everything until `wiz-lock` says that you are back. When the program crashes or is stopped, the screen stays locked.

### Passwords stay with the system

LoginWiz has no passwords of its own. It asks PAM, the part of Linux that checks passwords everywhere else, and does so in a second process. What you type is kept out of the swap file and out of crash reports, and is wiped after each try. [How it works](docs/how-it-works.md) has the details and the known weak spots.

### Your keyboard

The screen shows when Caps Lock is on and which keyboard language you type in. Esc clears the field.

## Build from source

You need a current stable Rust, 1.92 or later. On Debian and Ubuntu, first install two libraries:

```sh
sudo apt-get install build-essential pkg-config libpam0g-dev libxkbcommon-dev
```

```sh
cargo build --release
```

The program is `target/release/wiz-lock`. On Windows and macOS it builds as well, and only says that it is for Linux.

Before you send a change, run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

ShellWiz tests the lock screen on a small virtual computer: a wrong password, a crash and the right password.

## The Wiz family

LoginWiz belongs to the desktop of [ShellWiz](https://github.com/BatchRouter/ShellWiz), and will also work without it. The look comes from [CoreWiz](https://batchrouter.github.io/CoreWiz/). [StartWiz](https://batchrouter.github.io/StartWiz/) shows all tools. [BatchRouter](https://batchrouter.com) makes them.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
