# Saves the source needed to rebuild a version as dist\RenamerNext-<version>-source.zip.
# Never replaces an existing backup.
# Run from anywhere:  powershell -File scripts\backup-source.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { throw 'no version in Cargo.toml' }
$zip = "$root\dist\RenamerNext-$version-source.zip"
if (Test-Path -LiteralPath $zip) { throw "$zip already exists" }

New-Item -ItemType Directory -Force "$root\dist" | Out-Null
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

# target holds build output and test sandboxes with paths too long for PowerShell.
$files = foreach ($entry in Get-ChildItem -LiteralPath $root -Force) {
    if (-not $entry.PSIsContainer) { $entry }
    elseif ($entry.Name -notin 'target', 'dist') { Get-ChildItem -LiteralPath $entry.FullName -Recurse -File -Force }
}

$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($file in $files) {
        $name = $file.FullName.Substring($root.Length + 1).Replace('\', '/')
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $name)
    }
} finally {
    $archive.Dispose()
}

# Read it back: a backup that cannot be opened is no backup.
$check = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    if ($check.Entries.Count -ne @($files).Count) { throw "$zip is incomplete" }
    "$($check.Entries.Count) files -> $zip"
} finally {
    $check.Dispose()
}
& "$PSScriptRoot\checksums.ps1"
