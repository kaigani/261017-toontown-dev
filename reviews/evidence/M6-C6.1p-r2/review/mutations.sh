#!/usr/bin/env bash
set -u
E=reviews/evidence/M6-C6.1p-r2/review
export CARGO_BUILD_JOBS=3
for mode in bank scene; do
  python "$E/mutate.py" "$mode"
  cargo.exe test -p tt-executor --test c61p_commit_path --features test-hooks > "$E/mutation-$mode-path.txt" 2>&1
  echo "$mode commit_path exit $?" >> "$E/status.txt"
  cargo.exe test -p tt-executor --test c61_tools --features test-hooks > "$E/mutation-$mode-tools.txt" 2>&1
  echo "$mode c61_tools exit $?" >> "$E/status.txt"
  git.exe checkout -- crates/model/src/document/mod.rs
done
git.exe diff --exit-code -- crates/model/src crates/executor/src
git.exe status --short > "$E/step3-status.txt"
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add "$E"/mutation-*.txt "$E/status.txt" "$E/step3-status.txt" "$E/mutate.py" "$E/mutations.sh"
git.exe commit -m 'review: C61p round 2 step 3 map mutation evidence'
git.exe push origin HEAD:review/m6-c61p-r2
python "$E/mutate.py" delete
cargo.exe test -p tt-executor --test c61p_r2_batch --features test-hooks -- --ignored --nocapture > "$E/mutation-delete-batch.txt" 2>&1
echo "delete batch exit $?" >> "$E/status.txt"
cargo.exe test -p tt-executor --test c61p_commit_path --features test-hooks > "$E/mutation-delete-path.txt" 2>&1
echo "delete property exit $?" >> "$E/status.txt"
git.exe checkout -- crates/model/src/document/index.rs
git.exe diff --exit-code -- crates/model/src crates/executor/src
git.exe status --short > "$E/step4-status.txt"
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add crates/executor/tests/c61p_r2_batch.rs "$E/mutation-delete-batch.txt" "$E/mutation-delete-path.txt" "$E/status.txt" "$E/step4-status.txt"
git.exe commit -m 'review: C61p round 2 step 4 atomic batch mutation evidence'
git.exe push origin HEAD:review/m6-c61p-r2
