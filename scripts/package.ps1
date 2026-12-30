# Builds the release program and assembles the portable folder and ZIP in dist\.
# Run from anywhere:  powershell -File scripts\package.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# Panic messages and the debug record would otherwise carry this computer's user
# name into the released EXE. Cargo appends these flags to .cargo\config.toml.
$extra = "$root\target\package-config.toml"
New-Item -ItemType Directory -Force "$root\target" | Out-Null
[IO.File]::WriteAllText($extra, @"
[target.x86_64-pc-windows-msvc]
rustflags = ['--remap-path-prefix=$env:USERPROFILE=~', '-C', 'link-arg=/PDBALTPATH:%_PDB%']
"@)

Push-Location $root
try {
    cargo build --release --locked -p rn-app --config $extra
    if ($LASTEXITCODE -ne 0) { throw 'release build failed' }
    $version = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).packages |
        Where-Object name -eq 'rn-app' | Select-Object -ExpandProperty version
} finally { Pop-Location }

& "$PSScriptRoot\generate-licenses.ps1"

$name = "RenamerNext-$version-portable-x64"
$target = "$root\dist\$name"
New-Item -ItemType Directory -Force "$target\docs" | Out-Null
Copy-Item "$root\target\release\RenamerNext.exe" $target -Force
$bytes = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$target\RenamerNext.exe"))
if ($bytes.Contains($env:USERPROFILE)) { throw 'the EXE still contains the user profile path' }
foreach ($file in 'README.md', 'CHANGELOG.md', 'THIRD_PARTY_LICENSES.md', 'THIRD_PARTY_NOTICES.txt') {
    Copy-Item "$root\$file" $target -Force
}
Copy-Item "$root\ARCHITECTURE.md" $target -Force
Copy-Item "$root\docs\*.md" "$target\docs" -Force
# This file switches the program to portable mode.
[IO.File]::WriteAllText("$target\portable.txt",
    "Settings, presets and operation logs are stored in RenamerNext-data beside the program.`r`nDelete this file to use %APPDATA%\RenamerNext instead.`r`n")

$zip = "$root\dist\$name.zip"
Compress-Archive -Path "$target" -DestinationPath $zip -Force
& "$PSScriptRoot\checksums.ps1"
