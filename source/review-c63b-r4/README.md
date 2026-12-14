# Round 4 live closure check

Run `bash source/review-c63b-r4/run.sh N` in this worktree for steps 1 to 4.
Each step launches an isolated release application, constructs the rig through
agent commands, then uses real incremental pointer and scan-code key input.
Only the process launched by this harness is stopped. Profiles and discovery
credentials stay in ignored runtime storage. The release build ran once.

The launch and rig helpers derive from the previous live review. The checks
and image comparisons in steps.py belong to this review; they use no builder
comparison script or mask. Image distances are between independently captured
fill silhouettes and selection ink. Held screenshots exclude the pointer.

Results: reviews/M6-C6.3b-review-r4-live.md.
Evidence: reviews/evidence/M6-C6.3b-r4-live/.
