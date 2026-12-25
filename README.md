<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">LoginWiz</h1>
<p align="center">One lock screen and sign-in for your computer, in the look of your desktop.</p>

LoginWiz is at its start. There is no download yet, and nobody outside the project has reviewed it. Do not rely on it to protect a computer.

![The lock screen with a time, a name and a password that is being typed](docs/lock-screen.png)

![The sign-in screen with arrows to choose another person, the desktop to start, and buttons for sleep, restart and shut down](docs/sign-in-screen.png)

## What works

| | Lock screen | Sign-in screen | Security keys |
| --- | --- | --- | --- |
| Linux | Works in the ShellWiz session on Wayland | Works in our tests, not yet used on a real computer | Planned |
| Windows | A sign-in method on the screen of Windows, not yet used on a real computer | Same as the lock screen | Planned |
| macOS | To be found out | Planned | To be found out |

Each system allows something else. [The plan](docs/plan.md) says what, and in which order the parts come.

## Quick start

There are two programs for Linux and a library for Windows.

### The lock screen on Linux

[ShellWiz](https://github.com/BatchRouter/ShellWiz) starts `wiz-lock` in its own Wayland session once you turn it on under Settings, Lock screen.

Other Wayland desktops that know `ext-session-lock-v1` should work too, but we have not tried them.

To try it by hand, use a test account or a virtual computer. Copy the rules for the password check to their place:

```sh
sudo install -m 644 packaging/linux/wiz-lock.pam /etc/pam.d/wiz-lock
```

Without this file most systems refuse every password, and the screen stays locked. Then start `wiz-lock` in a Wayland session and type your password to get back.

### The sign-in screen on Linux

`wiz-greeter` needs the login service [greetd](https://git.sr.ht/~kennylevinsen/greetd) and the window manager of ShellWiz, `wiz-windows`. Try it on a virtual computer only. On Debian and Ubuntu, installing greetd also changes which sign-in screen the computer starts with.

Copy `wiz-greeter`, `wiz-windows` and `packaging/linux/wiz-sign-in` to `/usr/bin`, and the settings to their places:

```sh
sudo install -m 644 packaging/linux/greetd.toml /etc/greetd/config.toml
```

```sh
sudo install -m 644 packaging/linux/wiz-greeter.tmpfiles /usr/lib/tmpfiles.d/wiz-greeter.conf
```

Both files name the account `_greetd`, as on Debian and Ubuntu. Change it when your system has another one, often `greeter`. Then restart the computer.

If the screen does not start, `wiz-sign-in` shows the plain text sign-in of greetd. `journalctl -t wiz-sign-in` says why.

### Windows

Windows draws its own sign-in and lock screen. LoginWiz adds one more way to sign in there, next to the ways that Windows has. Try it on a virtual computer only. Build it, then open PowerShell as an administrator in this folder:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\setup.ps1 -Library target\release\wiz_provider.dll
```

It appears under the sign-in options the next time you lock the screen. To take it away again:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\setup.ps1 -Remove
```

If the sign-in screen does not work any more, start Windows in safe mode and run the second command there. In safe mode [Windows loads only its own password sign-in](https://techcommunity.microsoft.com/blog/microsoft-entra-blog/testing-a-credential-provider/243178).

## Features

### The screen stays locked when something goes wrong

The window manager hides everything until `wiz-lock` says that you are back. When the program crashes or is stopped, the screen stays locked.

### Passwords stay with the system

LoginWiz has no passwords of its own. On Windows it hands what you type to Windows. On Linux it asks PAM, the part that checks passwords everywhere else, and does so in a second process. What you type is kept out of the swap file and out of crash reports, and is wiped after each try. [How it works](docs/how-it-works.md) has the details and the known weak spots.

### People and desktops

The sign-in screen lists the people of the computer and the desktops that are installed, and remembers the last choice. A name that is not in the list can be typed. Desktops for X11 appear when `startx` is installed.

### Your keyboard

Both screens show when Caps Lock is on and which keyboard language you type in. Esc clears the field. On the sign-in screen the up and down keys change the person, and Tab goes through everything else.

## Build from source

You need a current stable Rust, 1.92 or later. On Debian and Ubuntu, first install two libraries:

```sh
sudo apt-get install build-essential pkg-config libpam0g-dev libxkbcommon-dev
```

```sh
cargo build --release
```

The programs are `target/release/wiz-lock` and `target/release/wiz-greeter`. On Windows and macOS they build as well, and only say that they are for Linux.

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
