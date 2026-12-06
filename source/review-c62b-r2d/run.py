import subprocess,sys
for n in map(int,sys.argv[1:]):
 subprocess.run(['timeout','530','python.exe','source/review-c62b-r2d/live.py',str(n)],check=True)
 subprocess.run(['python3','source/review-c62b-r2d/progress.py',str(n)],check=True)
 subprocess.run(['git.exe','add','source/review-c62b-r2d','reviews/M6-C6.2b-review-r2-live-d.md','reviews/evidence/M6-C6.2b-r2d'],check=True)
 subprocess.run(['git.exe','commit','-m',f'review: R2D step {n} evidence'],check=True)
 subprocess.run(['git.exe','push','origin','review/m6-c62b-r2'],check=True)
