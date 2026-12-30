# Generates the update-signing key pair (minisign format, ed25519) OUTSIDE the repo.
# Private key: %USERPROFILE%\.patchou-signing\patchou.key (never commit, never print).
# Public key:  %USERPROFILE%\.patchou-signing\patchou.pub -> its last line goes into
#              src-tauri/src/updater.rs (PUBLIC_KEY).
# Needs rsign2: cargo install rsign2 --locked --version 0.6.7
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:USERPROFILE '.patchou-signing'
$key = Join-Path $dir 'patchou.key'
$pub = Join-Path $dir 'patchou.pub'
if (Test-Path $key) { throw "$key already exists: not overwriting it." }
New-Item -ItemType Directory -Force $dir | Out-Null
# Passwordless so the release workflow can sign unattended; the GitHub secret protects it.
& rsign generate -W -c 'patchou update signing key' -p $pub -s $key
if ($LASTEXITCODE -ne 0) { throw 'rsign generate failed' }
# Owner-only access on the private key.
icacls $key /inheritance:r /grant:r "${env:USERNAME}:(R,W)" | Out-Null
Write-Host "Public key : $pub"
Write-Host "Private key: $key (goes into the GitHub secret PATCHOU_SIGNING_KEY, see docs/mises-a-jour.md)"
