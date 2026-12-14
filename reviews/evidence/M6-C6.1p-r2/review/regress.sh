#!/usr/bin/env bash
set -u
E=reviews/evidence/M6-C6.1p-r2/review
export CARGO_BUILD_JOBS=3
cargo.exe test -p tt-executor --test c61p_commit_path --features test-hooks -- observable_outputs_are_the_same_in_two_processes > "$E/ordering-builder.txt" 2>&1
echo "builder ordering exit $?" >> "$E/status.txt"
for n in 1 2; do
  export TT_C61P_R1_OUTPUT="C:/Users/kaiga/AppData/Local/Temp/c61p-r2-process-$n.txt"
  cargo.exe test -p tt-executor --test c61p_r1_processes --features test-hooks > "$E/ordering-r1-$n.txt" 2>&1
  echo "r1 ordering $n exit $?" >> "$E/status.txt"
done
cargo.exe test -p tt-executor --test c61p_r2_revisions --features test-hooks > "$E/revisions.txt" 2>&1
echo "r2 revisions exit $?" >> "$E/status.txt"
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add crates/executor/tests/c61p_r2_revisions.rs "$E"/ordering-*.txt "$E/revisions.txt" "$E/status.txt"
git.exe commit -m 'review: C61p round 2 step 5 ordering and net diff guards'
git.exe push origin HEAD:review/m6-c61p-r2
for suite in c61p_r1_random c61p_r1_revisions c61p_r1_memory c61a_r1_cache c61a_r2_reopen c52a_r1_history c12_r2_scale c21_r1_retention c12_invalidation_property; do
  cargo.exe test -p tt-executor --test "$suite" --features test-hooks > "$E/regression-$suite.txt" 2>&1
  echo "$suite exit $?" >> "$E/status.txt"
done
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add "$E"/regression-*.txt "$E/status.txt" "$E/regress.sh"
git.exe commit -m 'review: C61p round 2 step 6 unchanged regressions'
git.exe push origin HEAD:review/m6-c61p-r2
