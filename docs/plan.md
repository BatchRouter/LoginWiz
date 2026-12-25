# Plan

LoginWiz should look and feel the same on every system, as far as each system allows it.

## Rules

- The password that you have today always keeps working.
- The sign-in of the system stays installed and takes over when ours fails.
- Everything is off until you turn it on.
- Nothing becomes the default before somebody outside the project has reviewed it.

## Linux

Linux lets a program draw both screens.

1. The lock screen. It works. It can show a soft picture of the desktop behind the clock. The player and notifications are missing.
2. The sign-in screen, started by the login service [greetd](https://git.sr.ht/~kennylevinsen/greetd). greetd checks the password and starts the session, and LoginWiz draws the screen. It works in our tests. The package sets it up, brings back the old sign-in screen when ours fails, and can be removed again. Nobody has used it on a real computer yet.
3. Security keys through `pam-u2f`, and fingerprints through `fprintd`.
4. A window that asks for the administrator password.

## Windows

Windows draws its own sign-in and lock screen. A program can add a [credential provider](https://learn.microsoft.com/en-us/windows/win32/secauthn/credential-providers-in-windows), which is one more way to sign in on that screen, with its own picture and fields. It can serve both sign-in and unlocking.

1. A credential provider for accounts of this computer. It works in our tests, which choose it on the locked screen of Windows and type a wrong and the right password. Nobody has used it on a real computer yet.
2. Microsoft accounts and accounts of a company.
3. An installer that adds it and takes it away.
4. Security keys.

Microsoft advises to keep at least one of its own providers, so that you can always get in. LoginWiz will not hide them.

## macOS

A program can add an authorization plug-in. [XCreds](https://github.com/twocanoes/xcreds) shows that such a plug-in can put its own window in place of the login window. The lock screen allows less.

Open questions, to be answered on a real Mac before any code is written:

- What macOS 27 still allows.
- Which screen comes first when the disk is encrypted.
- Whether Touch ID keeps working on the lock screen.
