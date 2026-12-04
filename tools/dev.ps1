param([string[]] $CargoArgs = @())

$ErrorActionPreference = 'Stop'
$devToolsRoot = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev'
$env:RUSTUP_HOME = Join-Path $devToolsRoot 'rustup'
$env:CARGO_HOME = Join-Path $devToolsRoot 'cargo'
$env:CARGO_TARGET_DIR = Join-Path $devToolsRoot 'target'
$cargoBinary = Join-Path $env:CARGO_HOME 'bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargoBinary)) {
    throw 'The isolated Rust toolchain is absent. See docs/DEVELOPMENT.md.'
}
$CargoArgs = @($CargoArgs) + @($args)
if (-not $CargoArgs) { $CargoArgs = @('--help') }
& $cargoBinary @CargoArgs
exit $LASTEXITCODE
