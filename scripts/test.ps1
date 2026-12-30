# Builds every test program once and runs them side by side.
# Usage: scripts\test.ps1 [-Release] [-Package rn-core,rn-app]
param([switch]$Release, [string[]]$Package)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
$arguments = @('test', '--no-run', '--message-format=json', '--color=never')
if ($Release) { $arguments += '--release' }
if ($Package) { foreach ($p in $Package) { $arguments += '-p', $p } } else { $arguments += '--workspace' }

# Windows PowerShell takes anything on a program's error stream for a failure.
$ErrorActionPreference = 'Continue'
$programs = @()
$messages = @()
& cargo @arguments 2>$null | ForEach-Object {
    $line = $_ | ConvertFrom-Json
    if ($line.reason -eq 'compiler-artifact' -and $line.executable -and $line.profile.test) {
        $programs += [pscustomobject]@{ Exe = $line.executable; Folder = Split-Path $line.manifest_path }
    }
    if ($line.reason -eq 'compiler-message' -and $line.message.level -in 'error', 'warning') {
        $messages += $line.message.rendered
    }
}
$messages
if ($LASTEXITCODE -ne 0) { Write-Output 'BUILD FAILED'; exit 1 }

$ErrorActionPreference = 'Stop'
$log = Join-Path $root 'target\test-logs'
New-Item -ItemType Directory -Force $log | Out-Null
$running = foreach ($program in $programs) {
    $name = [IO.Path]::GetFileNameWithoutExtension($program.Exe)
    $out = Join-Path $log "$name.txt"
    $process = Start-Process $program.Exe -ArgumentList '--color=never' -WorkingDirectory $program.Folder `
        -RedirectStandardOutput $out -RedirectStandardError "$out.err" -WindowStyle Hidden -PassThru
    # Reading the handle now keeps the exit code available later.
    $null = $process.Handle
    [pscustomobject]@{ Name = $name; Process = $process; Out = $out }
}
$passed = 0; $failed = 0
foreach ($run in $running) {
    $run.Process.WaitForExit()
    $text = Get-Content $run.Out -Encoding utf8
    $summary = $text | Where-Object { $_ -match '^test result: \w+\. (\d+) passed; (\d+) failed' } | Select-Object -Last 1
    if ($summary -match '(\d+) passed; (\d+) failed') { $passed += [int]$Matches[1]; $failed += [int]$Matches[2] }
    if ($run.Process.ExitCode -ne 0) {
        if (-not $summary) { $failed++ }
        "---- $($run.Name)"
        $text | Where-Object { $_ -match 'FAILED|panicked|left:|right:|^assertion|\.rs:' }
        Get-Content "$($run.Out).err" -Encoding utf8 | Where-Object { $_ -match 'panicked|left:|right:|^assertion|^interface' }
    }
}
"passed $passed, failed $failed"
if ($failed -gt 0) { exit 1 }