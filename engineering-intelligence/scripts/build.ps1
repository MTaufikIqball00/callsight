# Build the engine for this machine and place it in the plugin's bin directory.
$ErrorActionPreference = 'Stop'
$plugin = Split-Path -Parent $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error 'cargo not found. Install a stable Rust toolchain (https://rustup.rs) and run this again.'
}
Push-Location (Join-Path $plugin 'rust-engine')
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'build failed' }
    $target = (cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json).target_directory
    $bin = New-Item -ItemType Directory -Force (Join-Path $plugin 'bin')
    $exe = Join-Path $bin 'engineering-intelligence.exe'
    Copy-Item -Force (Join-Path $target 'release/engineering-intelligence.exe') $exe
    & $exe --version
}
finally { Pop-Location }
