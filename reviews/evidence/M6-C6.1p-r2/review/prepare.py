from pathlib import Path
p=Path('crates/executor/tests')
s=(p/'c61p_index_weight.rs').read_text()
s=s[:s.index('#[test]')].replace('20_000','5_000')
s+='''// E-73 and E-77: compare the log's own estimate with allocations held alone, within 1.5 either way.
#[test]
fn independent_log_and_snapshot() {
    let (h, peg) = many(PEGS);
    renames(&h, &peg, 256);
    let (_, kept, counted) = tt_executor::hooks::log_counted(&h).unwrap();
    let taken = tt_executor::hooks::log_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let held = -net(&r);
    let ratio = held as f64 / counted as f64;
    println!("log: kept {kept}, counted {counted}, held {held}, ratio {ratio}");
    assert!((1.0/1.5..=1.5).contains(&ratio));
    drop(tt_executor::hooks::history_take(&h).unwrap());
    ok(&h, "checkpoint.create", json!({"name":"r2"}));
    renames(&h, &peg, 1);
    ok(&h, "checkpoint.restore", json!({"name":"r2"}));
    // Release the log first: the history measurement must count what history holds alone.
    drop(tt_executor::hooks::log_take(&h).unwrap());
    let (_, counted) = tt_executor::hooks::history_counted(&h).unwrap();
    let taken = tt_executor::hooks::history_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let held = -net(&r);
    let ratio = held as f64 / counted as f64;
    println!("snapshot history: counted {counted}, held {held}, ratio {ratio}");
    // E-73/E-77: held history, including a checkpoint snapshot, within 1.5 either way.
    assert!((1.0/1.5..=1.5).contains(&ratio));
}
'''
(p/'c61p_r2_memory.rs').write_text(s,encoding='ascii',newline='\n')
