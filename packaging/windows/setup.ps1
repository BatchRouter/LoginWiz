# Adds LoginWiz to the sign-in screen of Windows, or takes it away again:
#   setup.ps1 -Library wiz_provider.dll
#   setup.ps1 -Remove
# Run it as an administrator. The other ways to sign in stay as they are.
#Requires -RunAsAdministrator
param([string]$Library, [switch]$Remove)
$ErrorActionPreference = 'Stop'

$id = '{05646d88-d31a-4d9e-b525-9b5e17252d2f}'
$folder = Join-Path $env:ProgramFiles 'LoginWiz'
$class = "HKLM:\SOFTWARE\Classes\CLSID\$id"
$provider = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\$id"

if ($Remove) {
    # First the entry that makes Windows load it. Then nothing can be half gone.
    foreach ($place in $provider, $class, $folder) {
        if (Test-Path $place) { Remove-Item $place -Recurse -Force }
    }
    'Removed.'
    return
}
if (-not $Library) { throw 'Say which library: setup.ps1 -Library wiz_provider.dll' }

# Only administrators can change files in this folder.
New-Item $folder -ItemType Directory -Force | Out-Null
$target = Join-Path $folder 'wiz_provider.dll'
Copy-Item $Library $target -Force
New-Item "$class\InprocServer32" -Force | Out-Null
Set-Item $class 'LoginWiz'
Set-Item "$class\InprocServer32" $target
Set-ItemProperty "$class\InprocServer32" ThreadingModel Apartment
# Last, when everything it needs is there.
New-Item $provider -Force | Out-Null
Set-Item $provider 'LoginWiz'
'Added. You see it the next time you lock the screen.'
