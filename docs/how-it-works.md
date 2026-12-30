# How it works

On Linux two small programs ask for a password. `wiz-lock` runs as you, `wiz-greeter` runs as the account of the login service. Neither has extra rights. They share what is drawn, how typed text is kept, and how questions and answers are handled.

## Locking

1. The program asks the window manager for a lock with the Wayland protocol `ext-session-lock-v1`. From then on the window manager shows nothing but the surfaces of this program.
2. It draws one page per display, without the graphics card. Behind the clock is a soft picture of the desktop when `~/.cache/loginwiz/ground` holds one: 96 by 54 points, from the top left, each with one byte for red, green and blue. The desktop makes that file. The lock screen opens no picture files itself, and takes its own colors when the length is not right.
3. When the password is right, it tells the window manager to unlock, waits until that has arrived, and ends.

Ending in any other way does not unlock. The window manager keeps the screen locked and can start the program again. In the ShellWiz session only the program that the window manager started itself can lock and unlock.

## Music and notifications on the lock screen

The desktop decides what may be seen while the screen is locked. It listens on the socket `$XDG_RUNTIME_DIR/loginwiz/news`, which only the same person can open. The lock screen connects to it and tries again every 3 seconds when nobody is there.

Whenever something changes, the desktop sends the whole state as lines of text with tabs between the parts:

```text
song	pbta	Title	Artist
note	2	App	Text of the newest one
end
```

The letters of a song say that it plays (`p`) and which buttons work: back (`b`), play and pause (`t`) and forward (`a`). A `note` has the number of notifications of one app, the newest app first. Its text is empty when only the app may be seen. The lock screen sends back `before`, `toggle` or `after` when a button is pressed.

Unknown lines are left out. Texts are cut to 120 letters without control characters, at most 8 apps are kept, and a state longer than 16 KB ends the connection. Nothing on this socket can unlock the screen.

## Checking a password on the lock screen

The program starts itself a second time with `--check`. This second process talks to PAM with the rules in `/etc/pam.d/wiz-lock`, so nothing that PAM loads runs in the process that holds the lock.

The two processes talk over pipes. Each question of PAM is one line, and each answer is one line. Only exit status 0 counts as the right person. A crash, a signal or any text does not.

- The person is the owner of the process, read from the list of accounts. The environment is not asked.
- Texts from PAM are cut to one short line, without control characters.
- Typed text has one fixed place in memory, which stays out of the swap file where the system allows it. It is wiped after each try, and after 30 seconds without a key.
- Neither process leaves a crash file. Once they run, Linux does not let other programs of the same person read their memory.

## Signing in

1. The login service greetd starts `wiz-sign-in`, which starts the window manager with `wiz-greeter` as its only program.
2. `wiz-greeter` tells greetd who wants to sign in. greetd talks to PAM and passes its questions on. The answers go back over a private socket.
3. When greetd says that everything was right, `wiz-greeter` names the chosen desktop and ends. greetd then starts that desktop as this person.

Only the answer "success" of greetd counts. `wiz-greeter` never decides by itself who gets in, and could not start a desktop without greetd.

- People come from the list of accounts, in the range that the system uses for people. Desktops come from the folders `wayland-sessions` and `xsessions`, which only an administrator can change.
- The window manager starts no other program here, and its shortcuts for apps and settings are off.
- The last person and desktop are kept in `/var/lib/wiz-greeter`. Typed names are not kept.
- Sleep, restart and shut down are asked from the login service of the system, which refuses while others are signed in.
- When the window manager or the screen fails, `wiz-sign-in` ends with an error. After three times systemd starts `wiz-sign-in-setup failed`, which puts the old sign-in screen back. Without an old one, the text sign-in of greetd takes its place at the next start of greetd.
- When the screen breaks in the middle, the next one first tells greetd to forget the person who was being asked.

## On Windows

Windows loads `wiz_provider.dll`, a [credential provider](https://learn.microsoft.com/en-us/windows/win32/secauthn/credential-providers-in-windows), into the program that draws its sign-in and lock screen.

1. Windows says whose accounts are on the screen. The library offers a password field for each account of this computer. People with a Microsoft account or an account of a company do not get one yet.
2. You type the password. The library encrypts it with `CredProtect`, so that only Windows can read it, and packs it with the name of the account.
3. Windows checks it and shows what went wrong in the language of the computer.

If the Windows provider receives an unsupported request or cannot read a replacement user list, it drops its previous tiles. The next valid list can populate the sign-in screen again. Run `cargo test --locked -p wiz-provider` on Windows to check this with synthetic users. Leave the ignored sign-in test for a disposable VM.

Only Windows decides whether a password is right. The library never signs in by itself. The typed text is wiped when it was sent, when it was wrong and when another account is chosen.

The library runs inside the sign-in screen, with the same rights as that screen, so a mistake in it could take the screen down. That is why it is small, draws nothing itself, uses no settings and no network, and is checked with rules that forbid the usual causes of a crash.

`setup.ps1` puts it in the program folder, where only administrators can change files, and adds two entries to the registry. The ways to sign in that come with Windows stay.

## Weak spots of the Linux programs

- Accounts without a password open at once, because PAM lets them in.
- A program that already runs as you can stop the lock screen. The screen stays locked, but this can be used to keep you out. It could also change how your session starts the lock screen.
- The keys you type pass through the window manager and the keyboard library. Copies there are not wiped.
- The number of dots shows how long a short password is.
- PAM decides how long a wrong password takes. LoginWiz adds no wait of its own, except 3 seconds when PAM gives up without asking for anything.
- An expired account can still unlock. It was in use when the screen was locked.
- The sign-in screen shows the names of all people on the computer to everyone who can see it.
- A screen that hangs instead of ending does not bring the old one back. The other terminals, Ctrl+Alt+F1 to F6, still let you in.

## What a reviewer should look at first

[`check.rs`](../lock-screen/src/check.rs) talks to PAM and has most of the `unsafe` code. [`asking.rs`](../lock-screen/src/asking.rs) decides what counts as the right person. [`secret.rs`](../shared/src/secret.rs) holds the typed text. `open` in [`screen.rs`](../shared/src/screen.rs) is the only place that unlocks. [`greetd.rs`](../sign-in/src/greetd.rs) is the talk with greetd.

For Windows, [`packing.rs`](../windows/src/packing.rs) makes the block that Windows checks, and [`tile.rs`](../windows/src/tile.rs) keeps the typed text.
