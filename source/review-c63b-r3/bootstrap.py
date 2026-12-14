import ctypes, importlib.util, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'source/review-c52b'))
import live as old
D = old.d
D.e6.dpi_aware()
_mktemp = old.tempfile.mkdtemp
RUNTIME = ROOT/'source/review-c63b-r3/runtime'
RUNTIME.mkdir(parents=True, exist_ok=True)
old.tempfile.mkdtemp = lambda **kw: _mktemp(dir=RUNTIME, **kw)
sp = importlib.util.spec_from_file_location('measure', ROOT/'scripts/c61-top-measure.py')
M = importlib.util.module_from_spec(sp)
sp.loader.exec_module(M)
def front():
    h = D.window_handle()
    D.u32.GetForegroundWindow.restype = D.wintypes.HWND
    if h and D.u32.GetForegroundWindow() == h:
        return h
    if not D.c42.ensure_foreground(h):
        raise RuntimeError('foreground verification failed; input withheld')
    return h
D.front = front
def launch(app, user, discovery):
    p = M.measure42.launch(app, user, discovery, None)
    old.e.APP_PID['pid'] = p.pid
    return p
old.e.launch = launch
