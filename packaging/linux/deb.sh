#!/bin/sh
# Builds a Debian package with the sign-in screen:
#   deb.sh <wiz-greeter binary> <output folder>
# Installing it changes nothing yet. wiz-sign-in-setup turns the screen on. The
# lock screen is not in here, because it comes with ShellWiz.
set -eu
binary=$1 output=$2
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -n 1)
architecture=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
install -Dm755 "$binary" "$root/usr/bin/wiz-greeter"
install -Dm755 "$here/wiz-sign-in" "$root/usr/bin/wiz-sign-in"
install -Dm755 "$here/wiz-sign-in-setup" "$root/usr/sbin/wiz-sign-in-setup"
install -Dm644 "$here/greetd.toml" "$root/usr/share/loginwiz/greetd.toml"
install -Dm644 "$here/wiz-greeter.tmpfiles" "$root/usr/lib/tmpfiles.d/wiz-greeter.conf"
for unit in wiz-sign-in wiz-sign-in-old; do
    install -Dm644 "$here/$unit.service" "$root/usr/lib/systemd/system/$unit.service"
done
install -Dm644 "$here/../../LICENSE" "$root/usr/share/doc/loginwiz/copyright"
mkdir "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<CONTROL
Package: loginwiz
Version: $version
Architecture: $architecture
Maintainer: The LoginWiz authors <noreply@github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Section: x11
Priority: optional
Homepage: https://github.com/BatchRouter/LoginWiz
Depends: libc6 (>= 2.39), libxkbcommon0, greetd, shellwiz, systemd
Description: Sign-in screen in the look of the Wiz desktop
 LoginWiz draws the screen on which people sign in. The login service greetd
 checks the password and starts the desktop. It is off after the installation:
 "sudo wiz-sign-in-setup on" turns it on, and the sign-in screen that is there
 now takes over when it does not work.
CONTROL
cat >"$root/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
[ "$1" = configure ] || exit 0
systemd-tmpfiles --create wiz-greeter.conf || true
# The package greetd makes itself the sign-in screen as soon as it is
# installed. Nobody asked for that here, so the chosen one stays.
link=/etc/systemd/system/display-manager.service
chosen=$(cat /etc/X11/default-display-manager 2>/dev/null || true)
unit=/usr/lib/systemd/system/$(basename "${chosen:-none}").service
[ -f "$unit" ] || unit=/etc/systemd/system/$(basename "${chosen:-none}").service
case $(readlink "$link" || true) in
*/greetd.service) [ ! -f "$unit" ] || ln -sfT "$unit" "$link" ;;
esac
[ ! -d /run/systemd/system ] || systemctl daemon-reload
POSTINST
cat >"$root/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
[ "$1" = remove ] && wiz-sign-in-setup off
exit 0
PRERM
cat >"$root/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
[ ! -d /run/systemd/system ] || systemctl daemon-reload
[ "$1" != purge ] || rm -rf /var/lib/loginwiz /var/lib/wiz-greeter
POSTRM
chmod 755 "$root"/DEBIAN/p*
mkdir -p "$output"
dpkg-deb --root-owner-group --build "$root" "$output/loginwiz_${version}_$architecture.deb"
