# Builds the exe for publishing. A plain `cargo build --release` writes local folders, and
# with them the Windows user name, into the program.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$target = Join-Path $root 'target\publish'
$before = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
    cargo build --release --locked --manifest-path (Join-Path $root 'Cargo.toml') --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $before
}
$exe = Join-Path $target 'release\agent-status.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
foreach ($encoding in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    if ($encoding.GetString($bytes).IndexOf("\$env:USERNAME", [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "The exe contains the user name: $exe"
    }
}
Get-FileHash $exe -Algorithm SHA256 | Format-List
