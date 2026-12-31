# Build a fresh portable directory. Never package a working profile.
param([string]$OutputDirectory = 'dist')

$ErrorActionPreference = 'Stop'
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"$').Matches[0].Groups[1].Value
    $name = "Popik-v$version-win-x64"
    $release = Join-Path $OutputDirectory $name
    if ((Test-Path -LiteralPath $release) -or (Test-Path -LiteralPath "$release.zip")) {
        throw "Release already exists. Preserve it and use a fresh version or output directory."
    }
    # Rust embeds source locations in panic messages, even in stripped binaries.
    # Encode each flag separately so paths with spaces stay intact.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $roots = @((Get-Location).Path, (Resolve-Path -LiteralPath $cargoHome).Path)
    $flags = @()
    if ($originalFlags) {
        $flags += $originalFlags.Split([char]31)
    } elseif ($env:RUSTFLAGS) {
        $flags += $env:RUSTFLAGS.Trim() -split '\s+'
    }
    $flags += "--remap-path-prefix=$($roots[0])=popik"
    $flags += "--remap-path-prefix=$($roots[1])=cargo"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31

    # Link the MSVC runtime into the portable executable as well.
    cargo rustc --locked --release --bin popik -- -C target-feature=+crt-static
    if ($LASTEXITCODE) {throw "Build failed"}

    # Reject leaked machine paths before creating either distribution artifact.
    $image = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath 'target/release/popik.exe').Path)
    foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode, [Text.Encoding]::BigEndianUnicode) {
        $text = $encoding.GetString($image).Replace('/', '\')
        foreach ($root in ($roots + $HOME)) {
            if ($text.IndexOf($root, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "Local path found in binary. Check compiler path remapping."
            }
        }
    }
    New-Item -ItemType Directory -Path $release | Out-Null
    Copy-Item -LiteralPath 'target\release\popik.exe' -Destination "$release\Popik.exe"
    Copy-Item -LiteralPath 'LICENSE','THIRD_PARTY_NOTICES.txt' -Destination $release
    Compress-Archive -LiteralPath "$release\Popik.exe","$release\LICENSE","$release\THIRD_PARTY_NOTICES.txt" -DestinationPath "$release.zip"
    Write-Output $release
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
