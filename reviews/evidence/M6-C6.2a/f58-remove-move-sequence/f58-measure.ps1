# F-58: anim.key.remove, anim.key.move and the 1,000-key anim.function.key.set sequence on the plan scene, pinned to the
# performance cores and to the efficiency cores (F-39).
$S = '<scratch>'
$exe = '<worktree>\target\release\deps\c61p_measurements-23d43888ddcd2069.exe'
$env:TT_BUDGETS_SCENE = "$S\budgets\plan62.animpkg"
New-Item -ItemType Directory -Force "$S\f58" | Out-Null
$masks = [ordered]@{ 'pcores' = [int64]0x0000FFFF; 'ecores' = [int64]4294901760 }
$tests = @('key_remove_on_two_hundred_pegs', 'key_move_on_two_hundred_pegs', 'function_key_set_sequence_on_a_thousand_keys')
foreach ($t in $tests) {
  foreach ($k in $masks.Keys) {
    $p = Start-Process -FilePath $exe -ArgumentList "$t --exact --ignored --nocapture --test-threads=1" -NoNewWindow -PassThru -RedirectStandardOutput "$S\f58\$t-$k.out" -RedirectStandardError "$S\f58\$t-$k.err"
    $null = $p.Handle
    $p.ProcessorAffinity = [IntPtr]$masks[$k]
    $p.WaitForExit()
    "$t $k exit $($p.ExitCode)"
  }
}
