"""C71B-R3-02, the reproduction with the buttons clicked (ruling G-41 item 1).

The reviewer's harness (`source/review-c71b-r3/run.py`, unedited) ends its case 606 with the keyboard. This runs the same
steps through the same harness: the main window dragged over the bottom right corner, the first opening of the editor from
a fresh user directory, its capture, then a click with the real pointer on the button named on the command line.

    python reviews/evidence/M7-C7.1b-C7.2a-closure/first_place.py cancel
"""
import asyncio
import ctypes
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
HARNESS = ROOT / 'source/review-c71b-r3/run.py'
button = sys.argv[1]
assert button in ('ok', 'cancel')

text = HARNESS.read_text(encoding='utf-8')
tail = 'L.run=run\nasyncio.run(L.main(int(sys.argv[1])))'
assert text.rstrip().endswith(tail)
scope = {'__file__': str(HARNESS), '__name__': 'harness'}
exec(compile(text.rstrip()[: -len(tail)], str(HARNESS), 'exec'), scope)
L, D = scope['L'], scope['D']
bounds, native_drag, editor, main = (scope[k] for k in ('bounds', 'native_drag', 'editor', 'main'))
L.OUT = Path(__file__).resolve().parent
scope['helpers'].OUT = L.OUT


def work_area():
    r = D.wintypes.RECT()
    D.u32.SystemParametersInfoW(0x30, 0, ctypes.byref(r), 0)
    return [r.left, r.top, r.right, r.bottom]


async def run(t, _n):
    from PIL import ImageGrab

    t.click(t.sw('Red'))
    r = bounds(t)
    native_drag(
        t, [r[0] + 300, r[1] + 14], [D.u32.GetSystemMetrics(0) - 400, D.u32.GetSystemMetrics(1) - 240]
    )
    t.rec('mainBounds', bounds(t))
    L.key(0x0D, h=t.handle)
    await asyncio.sleep(3)
    t.edpage = D.Cdp(D.CDP_PORT, surface='colourEditor')
    editor(t)
    r, work = bounds(t), work_area()
    t.rec('editorBounds', r)
    t.rec('workArea', work)
    inside = r[0] >= work[0] and r[1] >= work[1] and r[2] <= work[2] and r[3] <= work[3]
    t.check('the editor lies wholly on the work area', inside)
    # The window without its invisible frame, so nothing behind it is kept.
    ImageGrab.grab(bbox=(r[0] + 8, r[1], r[2] - 8, r[3] - 8)).save(L.OUT / f'first-place-{button}.png')
    editing = t.handle
    t.click('colourEditor.' + button)
    await asyncio.sleep(1)
    t.check(f'a real click on {button} closes the editor', not D.u32.IsWindowVisible(D.wintypes.HWND(editing)))
    main(t)


L.run = run
asyncio.run(L.main(606))
(L.OUT / 'step606.json').replace(L.OUT / f'first-place-{button}.json')
