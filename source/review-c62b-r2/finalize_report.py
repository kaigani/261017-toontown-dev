from pathlib import Path
p=Path('reviews/M6-C6.2b-review-r2-live-c.md');s=p.read_text();s=s.replace('local diagnostics port 9237, copied prior launch helper. Scaling:', 'local diagnostics port 9237, copied prior launch helper. Scene length 48\nconfirmed by project.info.get; P, child D, camera, rotation keys and path\nrebuilt once per fresh launch. Scaling:')
s=s.replace('## Findings\n','## Findings\n\nCounts: P1 0, P2 4, P3 0. All 28 steps exercised; findings are not passes.\n')
s=s.replace('within 0.004 pixel. Fit includes all keys; grid state toggles false/true.', 'within 0.01 pixel. Fit includes all keys; grid off/on visually inspected in local captures.')
s=s.replace('Rulers use W/E on X, N on positive Y, F on positive Z; negative Y/Z ranges need separate check.', 'Ruler direction labels read: W/E on X, N on positive Y, F on positive Z (no negative Y/Z ticks in these fitted ranges).')
s=s.replace('five seconds sampled: drawn current frames31,8,32,8,32. After stop drawn line and scene both38; toolbar restored in minimal test layout.', 'five seconds sampled: drawn current frames32,8,32,8,32. After stop scene and line both38; drawn X480.789 versus ruler-derived480.7894, inside width580. Toolbar restored in test layout.')
s=s.replace('Steps not listed above have not yet been run.', 'No requested step left unexercised. Wheel, generic View commands, pivot\nprojection, skeleton/bone channels, budgets, default keys and other systems\nremain excluded as instructed. No product, builder test or builder script\nwas changed. Only this application\'s own launch PID was stopped each time.\n\nEvidence is reduced JSON state: history position/total, relevant controls,\nkeys/path/rulers and nine evenly spaced curve samples where present. Local\nplot captures were inspected and excluded from commits. Runtime profiles and\nconnection credentials are ignored. Test-only helper repairs/retries were\ncompleted before recording the final step result.\n\nP1 0, P2 4, P3 0.\nC62B-R2C-01: Static camera lists enabled FOV.\nC62B-R2C-02: Plain click cannot select a zero-handle spline key.\nC62B-R2C-03: Sync sequence leaves values on the wrong selected key.\nC62B-R2C-04: Projection key click leaves Frame/Value absent.')
# Keep each step to a short result plus a dedicated evidence line.
import re,textwrap
s=re.sub(r'^(\d+\. .+)$',lambda m:textwrap.fill(m.group(1),width=150,subsequent_indent='   '),s,flags=re.M)
p.write_text(s,encoding='utf-8',newline='\n')
for name in ['make.py','extend.py','fix.py','read_results.py','add_capture.py']:
 q=Path('source/review-c62b-r2')/name
 if q.exists():q.unlink()
