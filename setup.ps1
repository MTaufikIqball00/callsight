# Install or update all plugins for your user. Builds the engine only when needed.
#   pwsh -File setup.ps1            (or: powershell -ExecutionPolicy Bypass -File setup.ps1)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$market = 'engineering-intelligence-local'

function Invoke-Claude {
    & claude @args
    if ($LASTEXITCODE -ne 0) { throw "claude $args failed" }
}

if (-not (Get-Command claude -ErrorAction SilentlyContinue)) {
    throw 'claude not found. Install Claude Code first: https://code.claude.com/docs/en/setup'
}
$plugins = @('quant-research', 'research-first')

$engine = Join-Path $root 'engineering-intelligence'
$exe = Join-Path $engine 'bin/engineering-intelligence.exe'
$want = (Select-String -Path (Join-Path $engine 'rust-engine/Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$have = if (Test-Path $exe) { "$(& $exe --version)" } else { '' }
if ($have -ne "engineering-intelligence $want") {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Write-Host "Building the engine ($want); the first time takes a few minutes."
        & (Join-Path $engine 'scripts/build.ps1')
        $have = "$(& $exe --version)"
    }
}
if ($have -eq "engineering-intelligence $want") { $plugins = @('engineering-intelligence') + $plugins }
else { Write-Warning 'Skipping engineering-intelligence: it needs a Rust toolchain (https://rustup.rs). Install it and run this again.' }

if ("$(claude plugin marketplace list)" -match $market) { Invoke-Claude plugin marketplace update $market }
else { Invoke-Claude plugin marketplace add $root }
$installed = "$(claude plugin list)"
foreach ($p in $plugins) {
    if ($installed -match "$p@$market") { Invoke-Claude plugin update "$p@$market" }
    else { Invoke-Claude plugin install "$p@$market" }
}
Write-Host 'Done. Start a new Claude Code session to use the plugins.'
