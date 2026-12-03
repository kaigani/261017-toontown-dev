#!/usr/bin/env bash
E=reviews/evidence/M6-C6.1p-r2/review
python "$E/mutate.py" delete
cargo.exe test -p tt-executor --test c61p_r2_batch --features test-hooks -- --ignored --nocapture > "$E/mutation-delete-batch-corrected.txt" 2>&1
echo "corrected batch exit $?" >> "$E/status.txt"
git.exe checkout -- crates/model/src/document/index.rs
git.exe diff --exit-code -- crates/model/src crates/executor/src
python "$E/summarize.py"
git.exe add crates/executor/tests/c61p_r2_batch.rs "$E/mutate.py" "$E/mutation-delete-batch-corrected.txt" "$E/status.txt" "$E/batch-recheck.sh"
git.exe commit -m 'review: correct batch probe label and rerun step 4 mutation'
git.exe push origin HEAD:review/m6-c61p-r2
