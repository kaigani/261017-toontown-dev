from pathlib import Path
root=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
for name in ('step01-error.png','step02-error.png','empty-nested-detail.png','missing-nested-detail.png','missing-shake-detail.png'):
    (root/name).unlink(missing_ok=True)
