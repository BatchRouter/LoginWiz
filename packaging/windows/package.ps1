# Called by BuildWiz on its Windows x64 runner. Keep setup and removal together.
$ErrorActionPreference = 'Stop'
cargo build --release --locked -p wiz-provider
if ($LASTEXITCODE) { exit 1 }

$files = 'target/release/wiz_provider.dll', 'packaging/windows/setup.ps1', 'README.md', 'LICENSE', 'NOTICE', 'docs/how-it-works.md'
Compress-Archive -Path $files -DestinationPath dist/loginwiz-windows-x64.zip
