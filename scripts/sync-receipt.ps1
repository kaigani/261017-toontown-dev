<#
M8 C8.1b: the A/V sync receipt (SI-281), pinned to the performance cores and then the efficiency cores (ruling F-39),
each in a fresh application with its own user folder. The diagnostics build's `--timing-check-only sync` imports a
generated click track into the sample project and plays it for 60 s three times (cold with Force Frame Rate on, warm
on, warm off), sampling the device's heard position at every frame the Timeline presents; the report is
`<Out>/sync-pcores.json` and `<Out>/sync-ecores.json`, the click track and user folders beside them.

Build first (PowerShell, from the repository root):
  pnpm --dir desktop tauri build --no-bundle --config src-tauri/tauri.diagnostics.conf.json -- --locked -j 6
Then:
  scripts/sync-receipt.ps1 -Exe target/release/toontown.exe -Out $env:TEMP/sync-receipt

It needs this workstation's default audio output device and a desktop session (it opens the window). The masks are
the i9-13900K's (see scripts/pinned-receipt.ps1); pass -PMask and -EMask for another processor.
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Out,
    [int64]$PMask = 0x0000FFFF,
    [int64]$EMask = 0xFFFF0000L
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$runs = [ordered]@{ 'pcores' = $PMask; 'ecores' = $EMask }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
foreach ($kind in $runs.Keys) {
    $env:TT_CORES = $kind
    $user = Join-Path $Out "user-$kind"
    New-Item -ItemType Directory -Force $user | Out-Null
    $report = Join-Path $Out "sync-$kind.json"
    $argv = @('--timing-check', $report, '--timing-check-budgets', '--timing-check-only', 'sync', '--user-dir', $user)
    $p = Start-Process -FilePath $Exe -ArgumentList $argv -PassThru -RedirectStandardError (Join-Path $Out "sync-$kind.log")
    $null = $p.Handle
    $p.ProcessorAffinity = [IntPtr]$runs[$kind]
    $p.WaitForExit()
    "{0}: exit {1}, {2}" -f $kind, $p.ExitCode, $report
}
Remove-Item Env:TT_CORES
