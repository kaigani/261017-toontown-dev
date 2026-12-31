import subprocess, sys

SA = 'crates/executor/src/commands/sound_asset.rs'
SE = 'crates/executor/src/sound_engine.rs'
SM = 'crates/executor/src/commands/sound_model.rs'

variants = {
    'entry name': [(SA, 'let entry = format!("media/{id}-{short}.{}", file.probe.stream.format.extension());',
                    'let entry = format!("media/{id}.{}", file.probe.stream.format.extension());')],
    'engine check': [(SE, '''    if !crate::commands::sound_asset::holds_bytes(s, a) {
        return None;
    }
    let l = s.audio.loaded.get''', '''    let l = s.audio.loaded.get''')],
    'answers (asset, placement)': [
        (SA, 'let missing = !present(cx.session(), a);', 'let missing = cx.session().audio.missing.contains(id) || info.is_none();'),
        (SM, 'let missing = record.is_none_or(|a| !super::sound_asset::present(cx.session(), a));',
         'let missing = cx.session().audio.assets.get(&asset).is_none();'),
    ],
}

for name, edits in variants.items():
    saved = {}
    for p, new, old in edits:
        b = saved.setdefault(p, open(p, 'rb').read())
    for p, new, old in edits:
        b = open(p, 'rb').read().decode('utf-8')
        assert b.count(new) == 1, (name, p)
        open(p, 'wb').write(b.replace(new, old).encode('utf-8'))
    try:
        r = subprocess.run(['cargo', 'test', '-j', '6', '-p', 'tt-executor', '--features', 'test-hooks', '--no-fail-fast',
                            '--test', 'c81a_r2_cases', '--test', 'c81a_r2_relink_undo', '--', 'missing_blob', 'an_undone'],
                           capture_output=True)
        out = r.stdout.decode('utf-8', 'replace') + r.stderr.decode('utf-8', 'replace')
        lines = [l for l in out.splitlines() if l.startswith('test ') or 'panicked' in l or l.startswith('error')]
        print('==', name, 'exit', r.returncode)
        for l in lines:
            print('  ', l[:220])
    finally:
        for p, b in saved.items():
            open(p, 'wb').write(b)
