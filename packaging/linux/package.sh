#!/bin/bash
# Called by BuildWiz on its Linux x64 runner. The desktop checks run on a separate machine.
set -euo pipefail

cargo build --release --locked -p wiz-lock -p wiz-greeter
packaging/linux/deb.sh target/release/wiz-greeter target/package
cp "target/package/loginwiz_${APP_VERSION}_amd64.deb" dist/loginwiz-linux-x64.deb
tar -czf dist/loginwiz-linux-x64.tar.gz \
  README.md LICENSE NOTICE docs/how-it-works.md packaging/linux/wiz-lock.pam \
  -C target/release wiz-lock
tar -tzf dist/loginwiz-linux-x64.tar.gz | grep -Fx wiz-lock
dpkg-deb -c dist/loginwiz-linux-x64.deb | grep -F './usr/bin/wiz-greeter'
