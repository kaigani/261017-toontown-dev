# F-29 after F-58 (the typed estimate): anim.key.add on the plan scene, pinned to the performance and the efficiency cores (F-39).
# with the handler's phases, PROFK lines), pinned to the performance cores and to the efficiency cores (F-39).
$S = '<scratch>'
$exe = '<worktree>\target\release\deps\c61p_measurements-23d43888ddcd2069.exe'
$env:TT_BUDGETS_SCENE = "$S\budgets\plan62.animpkg"
New-Item -ItemType Directory -Force "$S\f29" | Out-Null
$masks = [ordered]@{ 'pcores' = [int64]0x0000FFFF; 'ecores' = [int64]4294901760 }
foreach ($k in $masks.Keys) {
  $p = Start-Process -FilePath $exe -ArgumentList 'key_add_on_two_hundred_pegs --ignored --nocapture --test-threads=1' -NoNewWindow -PassThru -RedirectStandardOutput "$S\f29\step7-$k.out" -RedirectStandardError "$S\f29\step7-$k.err"
  $null = $p.Handle
  $p.ProcessorAffinity = [IntPtr]$masks[$k]
  $p.WaitForExit()
  "$k exit $($p.ExitCode)"
}
