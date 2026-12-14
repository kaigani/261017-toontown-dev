<#
Ruling F-39 (standing): a budget receipt is taken twice, pinned to the performance cores and pinned to the efficiency
cores; the worse of the two is the figure compared with a bound, and every timing receipt names the core type it ran
on. This runs one measurement command both ways, each with TT_CORES set to the core type (the measurement tools write
it into their receipts as `cores`), standard output to <Out>-pcores.json and <Out>-ecores.json, standard error beside.

Usage (PowerShell, from the repository root):
  scripts/pinned-receipt.ps1 -Exe target/release/examples/c61_budgets.exe -Out c61-budgets
  scripts/pinned-receipt.ps1 -Exe python -Arguments '"scripts/c61-top-measure.py" "target/release/toontown.exe" "out"' -Out top

The masks default to this workstation's i9-13900K (logical processors 0-15 are the eight performance cores with their
hyperthreads, 16-31 the sixteen efficiency cores); pass -PMask and -EMask for another processor. Affinity set on the
started process is inherited by the processes it starts afterwards (an application's webview, a harness's application).
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Arguments = '',
    [Parameter(Mandatory = $true)][string]$Out,
    [int64]$PMask = 0x0000FFFF,
    [int64]$EMask = 0xFFFF0000L
)
$ErrorActionPreference = 'Stop'
$runs = [ordered]@{ 'pcores' = $PMask; 'ecores' = $EMask }
foreach ($kind in $runs.Keys) {
    $env:TT_CORES = $kind
    $start = @{
        FilePath = $Exe; NoNewWindow = $true; PassThru = $true
        RedirectStandardOutput = "$Out-$kind.json"; RedirectStandardError = "$Out-$kind.log"
    }
    if ($Arguments -ne '') { $start['ArgumentList'] = $Arguments }
    $p = Start-Process @start
    # The handle read while the process runs, so its exit code can be read after it ends.
    $null = $p.Handle
    $p.ProcessorAffinity = [IntPtr]$runs[$kind]
    $p.WaitForExit()
    "{0}: exit {1}, {2}" -f $kind, $p.ExitCode, "$Out-$kind.json"
}
Remove-Item Env:TT_CORES
