"""F-29: temporary phase timings (every inserted line ends with //PROF; restored with `git checkout` afterwards, never
committed). Applies F-38's run/commit timers (prof_f38.py, run first), then anim.key.add's handler phases and the
model's fast path. Run from the worktree root with a clean tree."""

G = 'if std::env::var_os("TT_PROF").is_some() { eprintln!("PROF %s {:.4}", %s.elapsed().as_secs_f64() * 1e3); } //PROF'


def sub(path, old, new):
    s = open(path, encoding="utf-8").read()
    assert s.count(old) == 1, (path, old[:60], s.count(old))
    open(path, "w", encoding="utf-8", newline="\n").write(s.replace(old, new, 1))


K = "crates/executor/src/commands/anim_key.rs"
sub(K, """    let mut edits = Vec::new();
    for (id, explicit) in &all {
        let e = node(&doc, id)?;
        let data = data_of(&doc, id, &mut budget)?;
        let mut edit = ChannelEdit::read(&doc, id)?;""",
    """    let mut edits = Vec::new();
    let mut __p = [std::time::Duration::ZERO; 4]; //PROF
    for (id, explicit) in &all {
        let e = node(&doc, id)?;
        let __t = std::time::Instant::now(); //PROF
        let data = data_of(&doc, id, &mut budget)?;
        __p[0] += __t.elapsed(); //PROF
        let __t = std::time::Instant::now(); //PROF
        let mut edit = ChannelEdit::read(&doc, id)?;
        __p[1] += __t.elapsed(); //PROF
        let __tk = std::time::Instant::now(); //PROF""")
sub(K, """        edit.stage(&mut changes)?;
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(KeyAddResult { keys: out })""",
    """        __p[2] += __tk.elapsed(); //PROF
        let __t = std::time::Instant::now(); //PROF
        edit.stage(&mut changes)?;
        __p[3] += __t.elapsed(); //PROF
        edits.push((data, edit));
    }
    if std::env::var_os("TT_PROF").is_some() { eprintln!("PROF keyadd.data_of {:.4}", __p[0].as_secs_f64() * 1e3); eprintln!("PROF keyadd.read {:.4}", __p[1].as_secs_f64() * 1e3); eprintln!("PROF keyadd.keys {:.4}", __p[2].as_secs_f64() * 1e3); eprintln!("PROF keyadd.edit_stage {:.4}", __p[3].as_secs_f64() * 1e3); } //PROF
    let __t = std::time::Instant::now(); //PROF
    changes.stage(cx)?;
    """ + (G % ("keyadd.model_stage", "__t")) + """
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(KeyAddResult { keys: out })""")

M = "crates/model/src/document/mod.rs"
sub(M, """        if let Some(fast) = self.keyed_element_ops(changes) {""",
    """        let __t = std::time::Instant::now(); //PROF
        let __fast = self.keyed_element_ops(changes); //PROF
        """ + (G % ("model.fast_total", "__t")) + """
        if let Some(fast) = __fast {""")
# Inside the fast path: the per-element edit, the check and the undo, and the derived rebuild.
sub(M, """            let mut issues = Issues::new(crate::object::MAX_ERRORS);
            element.check("", &mut issues);
            if !issues.is_empty() {
                return None;
            }
            // The undo, as""",
    """            let __tc = std::time::Instant::now(); //PROF
            let mut issues = Issues::new(crate::object::MAX_ERRORS);
            element.check("", &mut issues);
            if !issues.is_empty() {
                return None;
            }
            FAST_CHECK.with(|c| c.set(c.get() + __tc.elapsed())); //PROF
            // The undo, as""")
sub(M, """        if let Err(e) = next.rebuild_derived_from(self, keys) {
            return Some(Err(vec![e]));
        }
        if next.issues().iter().any(|i| i.severity == Severity::Error) {
            return None;
        }
        Some(Ok((next, commits)))""",
    """        if std::env::var_os("TT_PROF").is_some() { eprintln!("PROF model.fast_check {:.4}", FAST_CHECK.with(|c| c.replace(std::time::Duration::ZERO)).as_secs_f64() * 1e3); } //PROF
        let __tr = std::time::Instant::now(); //PROF
        if let Err(e) = next.rebuild_derived_from(self, keys) {
            return Some(Err(vec![e]));
        }
        """ + (G % ("model.fast_rebuild", "__tr")) + """
        let __ti = std::time::Instant::now(); //PROF
        if next.issues().iter().any(|i| i.severity == Severity::Error) {
            return None;
        }
        """ + (G % ("model.fast_issues", "__ti")) + """
        Some(Ok((next, commits)))""")
sub(M, """/// Whether two channels are equal but for their keys""",
    """thread_local! { static FAST_CHECK: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) }; } //PROF
/// Whether two channels are equal but for their keys""")
print("instrumented")
