# Lists the SHA-256 of the newest program and of every ZIP in dist\SHA256SUMS.txt.
# package.ps1 and backup-source.ps1 run it at their end.
$ErrorActionPreference = 'Stop'
$dist = "$(Split-Path $PSScriptRoot -Parent)\dist"
$exe = Get-ChildItem "$dist\RenamerNext-*-portable-x64\RenamerNext.exe" |
    Sort-Object { [version]($_.Directory.Name -replace '^RenamerNext-|-portable-x64$') } | Select-Object -Last 1
$sums = @("$((Get-FileHash -Algorithm SHA256 $exe.FullName).Hash)  $($exe.Directory.Name)/RenamerNext.exe")
$sums += Get-ChildItem "$dist\RenamerNext-*.zip" | Sort-Object Name | ForEach-Object {
    "$((Get-FileHash -Algorithm SHA256 $_.FullName).Hash)  $($_.Name)"
}
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sums -join "`r`n") + "`r`n")
$sums