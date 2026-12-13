"""Compare opaque black skin coverage, excluding the Camera's 1px frame guide.

The export and capture retain their full, equal size. Only comparison masks
exclude the same outermost pixel in each image; the guide is not artwork.
Distances use the symmetric Chebyshev distance between coverage-edge pixels.
"""
import importlib.util
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('raster',ROOT/'scripts/c63b-skin-raster.py')
m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
def compare(vp,kp):
    w,h,vr=m.decode_png(vp);kw,kh,kr=m.decode_png(kp)
    if (w,h)!=(kw,kh):raise ValueError('capture and export sizes differ')
    vm,vbg=m.coverage(w,h,vr);km,kbg=m.coverage(w,h,kr)
    for y in range(h):
        for x in range(w):
            if x in (0,w-1) or y in (0,h-1):vm[y][x]=km[y][x]=False
    vd=m.edge_distance(vm);kd=m.edge_distance(km)
    differing=[(x,y) for y in range(h) for x in range(w) if vm[y][x]!=km[y][x]]
    hausdorff=max(max((kd[y][x] for y in range(h) for x in range(w) if vd[y][x]==0),default=0),max((vd[y][x] for y in range(h) for x in range(w) if kd[y][x]==0),default=0))
    worst=max((kd[y][x] for x,y in differing),default=0)
    return {'size':[w,h],'cameraGuideExcludedPx':1,'viewArea':sum(map(sum,vm)),'kernelArea':sum(map(sum,km)),'differing':len(differing),'worstEdgeDistancePx':worst,'edgeHausdorffChebyshevPx':hausdorff,'background':{'view':vbg,'kernel':kbg},'pass':hausdorff<=2}
