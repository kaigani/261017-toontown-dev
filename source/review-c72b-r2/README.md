# C7.2b round 2 live review harness

Run from this worktree in Git Bash after the prescribed diagnostics release build:

    timeout 530 python source/review-c72b-r2/run.py 1

Cases 1-10 are the brief steps. Cases 44, 66, 81, 82, 88, 99, 101 and 110 are the focused controls recorded in the report. They use the same real foreground-checked pointer and scan-code input. The launcher deliberately omits --canvas-metrics, including the forced fallback of case 6. Requires Python, its image/numeric/MCP dependencies and an exclusive desktop.

The runtime is isolated under ignored runtime/. It contains all temporary projects, user preferences, service discovery, captures and logs and is removed at closure. No credential, remote or installed preference is changed. No sound source or unrelated service is touched. No product file is changed.

The prior harness is copied here so earlier review files remain untouched. cases.py supplies reusable input/capture helpers. round2.py defines this round. Supplemental merge helpers retain original observations and place their focused results in the main step packets. compact.py combines field captures and step supplements. finalize.py validates files, writes the report/receipt and removes only the verified runtime path. Run the merge helpers only after their supplemental cases have finished.

The source retains focused diagnostics so the finding can be reproduced. A failed historical timing sample or a corrected setup is explained in the report; it is not silently treated as a product finding. Full native marks without an existing palette button are recorded as the step 8 limit. No push or sign-in is performed.
