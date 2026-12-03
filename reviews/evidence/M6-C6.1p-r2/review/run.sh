#!/usr/bin/env bash
set -u
E=reviews/evidence/M6-C6.1p-r2/review
export TT_BUDGETS_SCENE=C:/Users/kaiga/AppData/Local/Temp/c61p-r2-plan62.animpkg
export CARGO_BUILD_JOBS=3
cargo.exe run --release -p tt-executor --example c61p_commit_profile > "$E/profile.json" 2> "$E/profile-build.txt"
echo "profile exit $?" >> "$E/status.txt"
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add "$E/budgets.json" "$E/budgets-build.txt" "$E/profile.json" "$E/profile-build.txt" "$E/status.txt"
git.exe commit -m 'review: C61p round 2 step 1 release measurements'
git.exe push origin HEAD:review/m6-c61p-r2
cargo.exe test --release -p tt-executor --features test-hooks --test c61p_index_weight -- --nocapture --test-threads 1 > "$E/builder-memory.txt" 2>&1
echo "builder memory exit $?" >> "$E/status.txt"
cargo.exe test --release -p tt-executor --features test-hooks --test c61p_r2_memory -- --nocapture --test-threads 1 > "$E/reviewer-memory.txt" 2>&1
echo "reviewer memory exit $?" >> "$E/status.txt"
python reviews/evidence/M6-C6.1p-r2/review/summarize.py
git.exe add crates/executor/tests/c61p_r2_memory.rs "$E/builder-memory.txt" "$E/reviewer-memory.txt" "$E/status.txt"
git.exe commit -m 'review: C61p round 2 step 2 allocator checks'
git.exe push origin HEAD:review/m6-c61p-r2
