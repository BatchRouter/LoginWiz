<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">LoginWiz</h1>
<p align="center">Test a Wayland lock screen, Linux greeter and Windows credential provider in a disposable virtual machine.</p>

**Experimental prototype for disposable virtual machines only.** Nobody outside the project has reviewed it. Do not rely on it to protect a computer. Keep the original sign-in method available and check that you can restore a snapshot before trying LoginWiz. Read the [testing and recovery guide](https://batchrouter.github.io/DocWiz/loginwiz/).

![The lock screen with a time, a name and a password that is being typed](docs/lock-screen.png)

![The sign-in screen with arrows to choose another person, the desktop to start, and buttons for sleep, restart and shut down](docs/sign-in-screen.png)

## What works

| | Lock screen | Sign-in screen | Security keys |
| --- | --- | --- | --- |
| Linux | Works in the ShellWiz session on Wayland | Works in our tests, not yet used on a real computer | Planned |
| Windows | A sign-in method on the screen of Windows, not yet used on a real computer | Same as the lock screen | Planned |
| macOS | To be found out | Planned | To be found out |

Each system allows something else. [The plan](docs/plan.md) says what, and in which order the parts come.

## Downloads for a disposable virtual computer

The [0.1.2 prototype](https://github.com/BatchRouter/LoginWiz/releases/tag/v0.1.2) is for testing only. Check your file against [SHA256SUMS](https://github.com/BatchRouter/LoginWiz/releases/download/v0.1.2/SHA256SUMS) and read the [recovery notes](docs/releases/0.1.2.md) before trying it.

- Linux x64: [lock screen and PAM rules](https://github.com/BatchRouter/LoginWiz/releases/download/v0.1.2/loginwiz-linux-x64.tar.gz) and [greeter package](https://github.com/BatchRouter/LoginWiz/releases/download/v0.1.2/loginwiz-linux-x64.deb).
- Windows x64: [credential provider and setup script](https://github.com/BatchRouter/LoginWiz/releases/download/v0.1.2/loginwiz-windows-x64.zip).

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

The package `loginwiz` for Debian, Ubuntu and Mint brings the sign-in screen, and needs the packages `shellwiz` and `greetd`. [Build it](#build-from-source) or download the test package from the [0.1.2 preview](https://github.com/BatchRouter/LoginWiz/releases/tag/v0.1.2). Try it on a virtual computer. For a local build, use the path to your own Debian package.

```sh
sudo apt install ./loginwiz-linux-x64.deb
```

Installing it changes nothing yet. This turns the screen on:

```sh
sudo wiz-sign-in-setup on
```

You see it the next time the computer starts. To go back to the old one:

```sh
sudo wiz-sign-in-setup off
```

The old sign-in screen has to stay installed. When ours fails three times in a row, the old one comes back by itself and stays. `journalctl -t wiz-sign-in` says why. Removing the package brings the old one back too.

On other distributions, look at [`packaging/linux`](packaging/linux) for the files. `greetd.toml` and `wiz-greeter.tmpfiles` name the account `_greetd`, which is often called `greeter` elsewhere.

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

The sign-in and lock screen share the DesignWiz controls pinned in the workspace. Check the locked build first. Test changes to sign-in only in a disposable virtual machine with a recovery snapshot.

You need a current stable Rust, 1.92 or later. On Debian and Ubuntu, first install two libraries:

```sh
sudo apt-get install build-essential pkg-config libpam0g-dev libxkbcommon-dev
```

```sh
cargo build --release
```

The programs are `target/release/wiz-lock` and `target/release/wiz-greeter`. This makes the package in the `target/package` directory:

```sh
packaging/linux/deb.sh target/release/wiz-greeter target/package
```

On Windows and macOS the programs build as well, and only say that they are for Linux. The library for Windows is `target\release\wiz_provider.dll`.

Before you send a change, run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

ShellWiz tests both screens on a small virtual computer: a wrong password, a crash and the right password. The checks here install and remove the package, and sign in through Windows.

## The Wiz family

LoginWiz belongs to the desktop of [ShellWiz](https://github.com/BatchRouter/ShellWiz), and will also work without it. The shared desktop controls come from [DesignWiz](https://batchrouter.github.io/DesignWiz/). [StartWiz](https://batchrouter.github.io/StartWiz/) shows all tools. [BatchRouter](https://batchrouter.com) makes them.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
