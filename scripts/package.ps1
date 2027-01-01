# Build a fresh portable directory. Never package a working profile.
param(
    [string]$OutputDirectory = 'dist',
    [string]$PreviewTask
)

$ErrorActionPreference = 'Stop'
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
$originalPreview = $env:POPIK_PREVIEW
$lock = $null
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    # Both modes copy the same Cargo output. Serialize the build and copy per worktree.
    $target = New-Item -ItemType Directory -Force -Path 'target'
    $lock = [IO.File]::Open((Join-Path $target.FullName '.package.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    $env:POPIK_PREVIEW = $null
    $version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"$').Matches[0].Groups[1].Value
    $product = $version
    $name = "Popik-v$version-win-x64"
    if ($PSBoundParameters.ContainsKey('PreviewTask')) {
        if ($PreviewTask -cnotmatch '\A[A-Z]{2,12}-[0-9]{2,5}\z') {
            throw 'Use a task ID such as UI-01 for -PreviewTask.'
        }
        $head = git rev-parse --verify HEAD
        if ($LASTEXITCODE -or $head -notmatch '^[0-9a-f]{40,64}$') { throw 'Cannot identify the preview commit.' }
        $revision = 'g' + $head.Substring(0,8)
        $changes = git status --porcelain --untracked-files=normal
        if ($LASTEXITCODE) { throw 'Cannot check the preview source.' }
        if ($changes) { $revision += '-dirty' }

        # Keep the counter local to the task even when the output directory changes.
        $state = New-Item -ItemType Directory -Force -Path 'dist/.preview'
        $counter = Join-Path $state.FullName "$PreviewTask.txt"
        $next = 1
        if (Test-Path -LiteralPath $counter) {
            $next = 1 + [int](Get-Content -LiteralPath $counter -Raw)
        }
        $number = $next.ToString('D2')
        $env:POPIK_PREVIEW = "$PreviewTask.$number.$revision"
        $product = "$version+preview.$env:POPIK_PREVIEW"
        $name = "Popik-v$version-preview-$PreviewTask-$number-$revision-win-x64"
    }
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
    $exe = (Resolve-Path -LiteralPath 'target/release/popik.exe').Path
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($exe).ProductVersion -cne $product) {
        throw 'Unexpected product version in the compiled EXE.'
    }
    $image = [IO.File]::ReadAllBytes($exe)
    foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode, [Text.Encoding]::BigEndianUnicode) {
        $text = $encoding.GetString($image).Replace('/', '\')
        foreach ($root in ($roots + $HOME)) {
            if ($text.IndexOf($root, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "Local path found in binary. Check compiler path remapping."
            }
        }
    }
    if ($env:POPIK_PREVIEW) {
        Set-Content -LiteralPath $counter -Encoding Ascii -Value $next
    }
    New-Item -ItemType Directory -Path $release | Out-Null
    [IO.File]::WriteAllBytes((Join-Path (Resolve-Path -LiteralPath $release).Path 'Popik.exe'), $image)
    Copy-Item -LiteralPath 'LICENSE','THIRD_PARTY_NOTICES.txt' -Destination $release
    Compress-Archive -LiteralPath "$release\Popik.exe","$release\LICENSE","$release\THIRD_PARTY_NOTICES.txt" -DestinationPath "$release.zip"
    Write-Output $release
} finally {
    if ($lock) { $lock.Dispose() }
    $env:POPIK_PREVIEW = $originalPreview
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
