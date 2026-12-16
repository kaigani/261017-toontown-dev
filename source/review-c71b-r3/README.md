# C7.1b closure harness

Run from this checkout in Git Bash after the diagnostics release build, with exclusive desktop access:

```sh
timeout 530 python source/review-c71b-r3/run.py 1
```

Cases 1 through 9 follow the closure brief. Case 606 is step 6 with the main window crossing the right and bottom edges; 707 is step 7 with no project, hence no current palette. Step 7's main case uses an empty palette with its referencing drawing removed so reopening cannot recover colours. Each action reopens that saved baseline, preserving any intermediate changes in an isolated scratch project first.

Before repeating a case, stop its application and run `python source/review-c71b-r3/reset-case.py NUMBER` to remove its remembered window placement. Credentials, projects, generated fixtures and process logs stay in the ignored runtime directory. The runner imports the round 2 harness and redirects its outputs and assets to this round; it changes no earlier harness file.

`cache-check.cjs` exercises unanswered, refused and late image answers against the actual cache class. `forty-cache.cjs` measures its held plus asked byte count for forty independent drawings and changing preferences. Their image-decoder boundary returns only size facts; the real-image quarter checks are in case 4. `place-read.py` records independent coordinate arithmetic for the read-only monitor cases. None of these is a substitute for the physical input cases.

Selected evidence is in reviews/evidence/M7-C7.1b-r3 and the report is reviews/M7-C7.1b-review-r3.md. Failed harness attempts and runtime folders are removed at closure. `peek.py`, `texture-digest.py` and `controls-digest.py` summarize selected evidence. `live-peek.py` reads the active diagnostic page without sending product input.
