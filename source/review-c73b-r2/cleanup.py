import shutil,time
from pathlib import Path
root=Path(__file__).resolve().parents[2]
target=(root/'source/review-c73b-r2/runtime').resolve()
assert target==root.resolve()/'source/review-c73b-r2/runtime'
assert target.parent.name=='review-c73b-r2' and target.name=='runtime'
for attempt in range(30):
    try:
        if target.exists():shutil.rmtree(target)
        break
    except PermissionError:
        if attempt==29:raise
        time.sleep(.5)
assert not target.exists()
print('Removed only the review harness runtime folder; free GiB',round(shutil.disk_usage(root).free/2**30,1))
