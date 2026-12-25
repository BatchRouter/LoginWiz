#!/bin/bash
# For a computer that is thrown away afterwards: installs the package from this
# folder next to a made-up old sign-in screen, turns it on, breaks it, and
# removes it again. The window manager of ShellWiz is made up here as well.
set -u
[ "${CI:-}${THROW_AWAY:-}" ] || { echo "This changes the sign-in of the computer. Set THROW_AWAY=1 if that is fine."; exit 1; }
package=$(realpath "$1"/loginwiz_*.deb)
link=/etc/systemd/system/display-manager.service
bad=0
is() { if [ "$1" = "$2" ]; then echo "OK: $3"; else echo "NOT OK: $3: $1"; bad=1; fi; }
now() { basename "$(readlink -f $link)"; }
# becomes STATE UNIT WHAT: within a minute and a half.
becomes() {
    for _ in $(seq 180); do [ "$(systemctl is-active "$2")" = "$1" ] && break; sleep .5; done
    is "$(systemctl is-active "$2")" "$1" "$3"
}

cat >/usr/lib/systemd/system/old-screen.service <<'UNIT'
[Service]
ExecStart=/bin/sleep infinity
[Install]
Alias=display-manager.service
UNIT
echo /usr/sbin/old-screen >/etc/X11/default-display-manager || { mkdir -p /etc/X11; echo /usr/sbin/old-screen >/etc/X11/default-display-manager; }
systemctl enable old-screen 2>/dev/null

# Works while /run/broken is not there.
shell=$(mktemp -d)
mkdir -p "$shell/DEBIAN" "$shell/usr/bin"
printf 'Package: shellwiz\nVersion: 99\nArchitecture: all\nMaintainer: Nobody <noreply@github.com>\nDescription: made up\n' >"$shell/DEBIAN/control"
printf '#!/bin/sh\n[ -e /run/broken ] && exit 1\nexec sleep infinity\n' >"$shell/usr/bin/wiz-windows"
chmod 755 "$shell" "$shell/usr/bin/wiz-windows"
dpkg-deb --root-owner-group --build "$shell" /tmp/shellwiz.deb >/dev/null
apt-get install --yes --no-install-recommends /tmp/shellwiz.deb "$package" >/tmp/install.txt 2>&1 || { tail -n 30 /tmp/install.txt; exit 1; }

is "$(now)" old-screen.service "installing changes nothing"
is "$(wiz-sign-in-setup)" off "it says that it is off"
is "$(stat -c '%U %a' /var/lib/wiz-greeter)" "_greetd 700" "the last person has a place"
is "$(setpriv --reuid=65534 --clear-groups wiz-sign-in-setup on 2>/dev/null; now)" old-screen.service "only an administrator can turn it on"

wiz-sign-in-setup on
is "$(now)" wiz-sign-in.service "it is on"
systemctl start display-manager
sleep 3
is "$(pgrep -c -u _greetd -x sleep)" 1 "it runs as the account of the login service"
wiz-sign-in-setup off
is "$(now)" old-screen.service "it is off again"
is "$(systemctl is-active wiz-sign-in)" active "and nobody was thrown out"
systemctl stop wiz-sign-in

wiz-sign-in-setup on
touch /run/broken
systemctl start display-manager
becomes active old-screen "the old screen takes over from a broken one"
is "$(now)" old-screen.service "and is there at the next start too"
systemctl stop old-screen
rm /run/broken
systemctl reset-failed wiz-sign-in

wiz-sign-in-setup on
apt-get purge --yes loginwiz >/tmp/remove.txt 2>&1 || { tail -n 30 /tmp/remove.txt; bad=1; }
is "$(now)" old-screen.service "removing it brings the old screen back"
is "$(ls -d /usr/share/loginwiz /var/lib/loginwiz /var/lib/wiz-greeter /usr/sbin/wiz-sign-in-setup 2>/dev/null)" "" "nothing is left"
[ $bad = 0 ] || journalctl --no-pager -n 60 -u wiz-sign-in -u wiz-sign-in-old -t wiz-sign-in
exit $bad
