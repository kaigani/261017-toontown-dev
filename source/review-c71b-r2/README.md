# Round 2 live review harness

The report is `reviews/M7-C7.1b-review-r2-live.md`; its captures and small summaries are in `reviews/evidence/M7-C7.1b-r2-live/`.

Use Git Bash in this worktree. Build the diagnostics release first as the review brief requires. Run one application at a time, with exclusive GUI access:

```sh
timeout 530 python source/review-c71b-r2/live.py 1
```

Numbered cases are 1 through 26. Auxiliary 316 repeats case 16 on WebGPU; 318 repeats case 18 on WebGPU; 324 reuses case 24's user directory and saved project to check geometry after relaunch; 310 records the target-deletion notice at animation/compositor boundaries. Case 26 imports the shortcut file five times without closing Preferences between imports.

Runtime discovery credentials, isolated settings, projects and generated image fixtures are ignored. `finish_step.py` updates one assessment; `commit.sh` commits and pushes that step. `finalize.py` audits completed cases, produces the closure table, normalizes text and removes stale harness-error captures. `close_assessment.py` records the withdrawal of the deletion-notice suspicion after case 310 showed the required line.

The native-input helpers verify foreground ownership and control reachability. Native menu travel enters its popup before crossing horizontally, avoiding accidental switches to an adjacent menu. Real pointer moves use multiple increments; drags use twelve waypoints; keys use scan codes.
