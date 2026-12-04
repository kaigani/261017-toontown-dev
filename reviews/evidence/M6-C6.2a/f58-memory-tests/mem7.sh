#!/bin/sh
# F-58: the seven memory tests (unchanged), one cargo invocation, -j 3, with their printed ratios. $1: the log name.
cd <worktree> || exit 1
S=<scratch>
cargo test -j 3 -p tt-executor --features test-hooks --test c52a_history_size --test c52a_r1_history --test c52a_history_bound --test c52a_r2_fixes --test c61p_r1_memory --test c61p_r2_memory --test c61p_index_weight -- --nocapture --test-threads 1 > "$S/$1.log" 2>&1
echo "exit $?"
grep -E "^test result|FAILED|panicked" "$S/$1.log" | head -20
