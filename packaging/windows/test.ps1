# For a computer that is thrown away afterwards: makes an account, signs in with
# it through the library, and adds and removes the library as a person would.
$ErrorActionPreference = 'Stop'
$id = '05646d88-d31a-4d9e-b525-9b5e17252d2f'

$env:WIZ_TEST_USER = 'wiz-test'
$env:WIZ_TEST_PASSWORD = "å€ $([guid]::NewGuid())"
$secret = ConvertTo-SecureString $env:WIZ_TEST_PASSWORD -AsPlainText -Force
New-LocalUser $env:WIZ_TEST_USER -Password $secret | Out-Null
Add-LocalGroupMember -SID S-1-5-32-545 -Member $env:WIZ_TEST_USER
cargo test --locked -p wiz-provider -- --ignored
if ($LASTEXITCODE) { exit 1 }

# The number of ways that Windows would load.
$ways = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers'
function Count { (Get-ChildItem $ways).Count }
$before = Count
cargo build --locked -p wiz-provider
if ($LASTEXITCODE) { exit 1 }
& "$PSScriptRoot\setup.ps1" -Library target\debug\wiz_provider.dll
if ((Count) -ne $before + 1) { throw 'Windows does not know it.' }
# In a process of its own, because the library stays loaded there.
powershell -NoProfile -Command "[Activator]::CreateInstance([type]::GetTypeFromCLSID('$id')) | Out-Null; exit [int](-not `$?)"
if ($LASTEXITCODE) { throw 'Windows cannot load it.' }
& "$PSScriptRoot\setup.ps1" -Remove
if ((Count) -ne $before) { throw 'Something is left, or too much is gone.' }
if (Test-Path "$env:ProgramFiles\LoginWiz") { throw 'The folder is still there.' }
'All good.'
