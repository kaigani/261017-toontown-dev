"""F-38 item 2: temporary phase timings for one staged command (every inserted line ends with //PROF; the files are
restored with `git checkout` afterwards, never committed). Run from the worktree root with a clean tree."""

G = 'if std::env::var_os("TT_PROF").is_some() { eprintln!("PROF %s {:.4}", %s.elapsed().as_secs_f64() * 1e3); } //PROF'


def sub(path, old, new):
    s = open(path, encoding="utf-8").read()
    assert s.count(old) == 1, (path, old[:60], s.count(old))
    s = s.replace(old, new, 1)
    open(path, "w", encoding="utf-8", newline="\n").write(s)


def timed(name, var, indent):
    return indent + (G % (name, var)) + "\n"


R = "crates/executor/src/run.rs"
C = "crates/executor/src/cx.rs"
SS = "crates/executor/src/session.rs"
EX = "crates/executor/examples/c61p_commit_profile.rs"

# Before the handler (run_staged only): the observation of the session and the rollback capture.
sub(R,
    "        let typing = self.typing.clone();\n        let session = self.take_session();\n"
    "        let before = observe(&session);\n        let rollback = Rollback::take(&session);\n",
    "        let typing = self.typing.clone();\n        let session = self.take_session();\n"
    "        let __t_pre = std::time::Instant::now(); //PROF\n"
    "        let before = observe(&session);\n        let rollback = Rollback::take(&session);\n"
    + timed("pre", "__t_pre", "        "))

# The handler (its staging is timed again inside, as `stage`).
sub(R,
    "        let outcome = step(&mut cx).and_then(|result| {\n",
    "        let __t_h = std::time::Instant::now(); //PROF\n"
    "        let __step = step(&mut cx); //PROF\n"
    + timed("handler", "__t_h", "        ")
    + "        let outcome = __step.and_then(|result| {\n")

# The staged commit's finish (stamping, revisions, change records).
sub(R,
    "            if let Some(t) = cx.finish_staged(label)? {\n                txns.push(t);\n            }\n"
    "            for t in &mut txns {",
    "            let __t_f = std::time::Instant::now(); //PROF\n"
    "            let __fin = cx.finish_staged(label); //PROF\n"
    + timed("finish", "__t_f", "            ")
    + "            if let Some(t) = __fin? {\n                txns.push(t);\n            }\n"
    "            for t in &mut txns {")

# Acceptance (history, revision log, events), and the revision log's commit inside it.
sub(R,
    "                    match self.accept(&mut session, rollback, txns, effects, origin, command) {\n",
    "                    let __t_a = std::time::Instant::now(); //PROF\n"
    "                    let __acc = self.accept(&mut session, rollback, txns, effects, origin, command); //PROF\n"
    + timed("accept", "__t_a", "                    ")
    + "                    match __acc {\n")
sub(R,
    "            p.log_commit(t.rev, back_of(&t), t.before.clone(), &t.after, earlier_revs(&t));\n",
    "            let __t_l = std::time::Instant::now(); //PROF\n"
    "            p.log_commit(t.rev, back_of(&t), t.before.clone(), &t.after, earlier_revs(&t));\n"
    + timed("accept.log", "__t_l", "            "))

# The revision log's record weight, the structure walk in it, and the budget pass.
sub(SS,
    "        let weight = snapshot_weight(&before, after);\n",
    "        let __t_w = std::time::Instant::now(); //PROF\n"
    "        let weight = snapshot_weight(&before, after);\n"
    + timed("accept.log.weight", "__t_w", "        "))
sub(SS,
    "    let index = structure_weight(before, after);\n",
    "    let __t_x = std::time::Instant::now(); //PROF\n"
    "    let index = structure_weight(before, after);\n"
    + timed("accept.log.weight.structure", "__t_x", "    "))
sub(SS,
    "        self.fit_log_budget();\n        while self.log.len() > REV_LOG_LEN",
    "        let __t_b = std::time::Instant::now(); //PROF\n"
    "        self.fit_log_budget();\n"
    + timed("accept.log.budget", "__t_b", "        ")
    + "        while self.log.len() > REV_LOG_LEN")

# The handler's staging of the document change (entries patched, the staged document made).
sub(C,
    "        let doc = self.staging_doc()?;\n        // The redo of a new step is the verified patch its first undo returns (`replay`).\n",
    "        let __t_s = std::time::Instant::now(); //PROF\n"
    "        let doc = self.staging_doc()?;\n        // The redo of a new step is the verified patch its first undo returns (`replay`).\n")
sub(C,
    "        staged.structural |= structural;\n        Ok(())\n    }\n",
    "        staged.structural |= structural;\n"
    + timed("stage", "__t_s", "        ")
    + "        Ok(())\n    }\n")

# Each call's wall time in the profile example, on standard error.
sub(EX,
    "            ms.push(t.elapsed().as_secs_f64() * 1e3);\n",
    "            ms.push(t.elapsed().as_secs_f64() * 1e3);\n"
    "            eprintln!(\"PROF total {:.4}\", t.elapsed().as_secs_f64() * 1e3); //PROF\n")
print("instrumented")
