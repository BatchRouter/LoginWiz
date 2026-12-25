# How the lock screen works

`wiz-lock` is a small program that runs as you, without extra rights.

## Locking

1. The program asks the window manager for a lock with the Wayland protocol `ext-session-lock-v1`. From then on the window manager shows nothing but the surfaces of this program.
2. It draws one page per display, without the graphics card.
3. When the password is right, it tells the window manager to unlock, waits until that has arrived, and ends.

Ending in any other way does not unlock. The window manager keeps the screen locked and can start the program again. In the ShellWiz session only the program that the window manager started itself can lock and unlock.

## Checking a password

The program starts itself a second time with `--check`. This second process talks to PAM with the rules in `/etc/pam.d/wiz-lock`, so nothing that PAM loads runs in the process that holds the lock.

The two processes talk over pipes. Each question of PAM is one line, and each answer is one line. Only exit status 0 counts as the right person. A crash, a signal or any text does not.

- The person is the owner of the process, read from the list of accounts. The environment is not asked.
- Texts from PAM are cut to one short line, without control characters.
- Typed text has one fixed place in memory, which stays out of the swap file where the system allows it. It is wiped after each try, and after 30 seconds without a key.
- Neither process leaves a crash file. Once they run, Linux does not let other programs of the same person read their memory.

## Weak spots

- Accounts without a password open at once, because PAM lets them in.
- A program that already runs as you can stop the lock screen. The screen stays locked, but this can be used to keep you out. It could also change how your session starts the lock screen.
- The keys you type pass through the window manager and the keyboard library. Copies there are not wiped.
- The number of dots shows how long a short password is.
- PAM decides how long a wrong password takes. LoginWiz adds no wait of its own, except 3 seconds when PAM gives up without asking for anything.
- An expired account can still unlock. It was in use when the screen was locked.

## What a reviewer should look at first

[`check.rs`](../lock-screen/src/check.rs) talks to PAM and has most of the `unsafe` code. [`asking.rs`](../lock-screen/src/asking.rs) decides what counts as the right person. [`secret.rs`](../lock-screen/src/secret.rs) holds the typed text. `open` in [`screen.rs`](../lock-screen/src/screen.rs) is the only place that unlocks.
