# Build a fresh portable directory. Never package a working profile.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"$').Matches[0].Groups[1].Value
    $name = "Popik-v$version-win-x64"
    $release = Join-Path (Get-Location) "dist\$name"
    if ((Test-Path -LiteralPath $release) -or (Test-Path -LiteralPath "$release.zip")) {
        throw "Release already exists. Preserve it and use a fresh version or output directory."
    }
    # Link the MSVC runtime into the portable executable as well.
    cargo rustc --locked --release --bin popik -- -C target-feature=+crt-static
    if ($LASTEXITCODE) {throw "Build failed"}
    New-Item -ItemType Directory -Path $release | Out-Null
    Copy-Item -LiteralPath 'target\release\popik.exe' -Destination "$release\Popik.exe"
    Copy-Item -LiteralPath 'LICENSE','THIRD_PARTY_NOTICES.txt' -Destination $release
    Compress-Archive -LiteralPath "$release\Popik.exe","$release\LICENSE","$release\THIRD_PARTY_NOTICES.txt" -DestinationPath "$release.zip"
    Write-Output $release
} finally {
    Pop-Location
}
