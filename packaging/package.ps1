# Builds dist\T50Control-<version>-portable.zip:
#   T50Control\t50-control.exe   GUI (static C runtime: no VC++ redistributable needed)
#   T50Control\t50-cli.exe       command-line tool
#   T50Control\portable          marker: settings, log and backups go to .\data next to the exe
#   T50Control\README.txt, LICENSE, licenses\*.txt (embedded fonts)
# Run: packaging\package.cmd (or: powershell -ExecutionPolicy Bypass -File packaging\package.ps1)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
}
$ver = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

cargo test -q -p t50-proto
if ($LASTEXITCODE -ne 0) { throw "t50-proto tests failed" }

# Static CRT, own target dir so normal builds are not invalidated.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release -p t50-control --target-dir target\portable
$code = $LASTEXITCODE
Remove-Item Env:RUSTFLAGS
if ($code -ne 0) { throw "cargo build failed" }

$name = "T50Control-$ver-portable"
$out = Join-Path $root "dist\$name"
$stage = Join-Path $out 'T50Control'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item target\portable\release\t50-control.exe $stage
Copy-Item target\portable\release\t50-cli.exe $stage
Copy-Item packaging\README.txt $stage
Copy-Item LICENSE $stage
# Embedded fonts are OFL-1.1 / Apache-2.0: ship their licences with the binary.
New-Item -ItemType Directory -Force (Join-Path $stage 'licenses') | Out-Null
Copy-Item app\res\fonts\*.txt (Join-Path $stage 'licenses')
Set-Content -Path (Join-Path $stage 'portable') -Value 'Portable copy: settings, log and backups are kept in the data folder next to t50-control.exe.'
$zip = Join-Path $root "dist\$name.zip"
Compress-Archive -Path $stage -DestinationPath $zip -Force
Write-Host "Done: $zip"
