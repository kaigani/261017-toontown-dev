# C7.2b live review harness

Run in this Windows checkout from Git Bash after the diagnostics release build in the build receipt. Requires Python with Pillow and websocket-client, Node dependencies, and the native desktop. Example:

```
timeout 530 python source/review-c72b-r1/run.py 3
```

Cases 1-15 correspond to brief steps. Supplements: 16 sheet menus, 17 creation page, 18 built-in Rename, 19 native checkmark, 22 row persistence, 33 shadow fields, 40/41 stale reopened view, 55 committed screenshot, 77 WebGPU comparisons, 114 process scale, 120 speed fallback, 155 focused document history. See the report for which probes establish each final result.

`input.py` is a private copy of the earlier live input harness. Inputs check the foreground window, keys use physical scan codes, and drags use twelve moves. Diagnostic page reads locate controls and inspect displayed state; they send no DOM input. Runtime projects, credentials and logs are isolated under ignored `runtime/` and removed at closure. Running a case recreates it. No product file is changed.

`fallback_hook.py` reaches the actual EffectFallback controller through the existing React cleanup closure and supplies artificial redraw completion times and context flags. It tests state transitions, not software-renderer performance. Case 114 changes only the launched process scale.

Cases initially write stepNN.json and captures. `package_evidence.py` consolidates compact JSON packets and contact sheets, maps names in evidence-map.json, and enforces packet limits. `record.py` reads the individual case result before packaging. Final evidence contains summaries and selected captures, with no credentials or raw logs. All tests require exclusive desktop input. No push or sign-in is performed.
