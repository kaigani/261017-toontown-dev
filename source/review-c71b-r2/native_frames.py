"""Read the Colour panel at compositor boundaries. No application state or input is changed."""
import ctypes, threading, time
from ctypes import wintypes
from PIL import Image

class BitmapInfo(ctypes.Structure):
    _fields_=[('size',wintypes.DWORD),('width',wintypes.LONG),('height',wintypes.LONG),('planes',wintypes.WORD),('bits',wintypes.WORD),('compression',wintypes.DWORD),('imageSize',wintypes.DWORD),('xppm',wintypes.LONG),('yppm',wintypes.LONG),('used',wintypes.DWORD),('important',wintypes.DWORD),('colours',wintypes.DWORD*3)]

class Frames:
    def __init__(self,rect):
        self.rect=rect;self.frames=[];self.error=None;self.ready=threading.Event();self.thread=threading.Thread(target=self.run)
    def start(self):self.thread.start();self.ready.wait(3)
    def run(self):
        user=ctypes.windll.user32;g=ctypes.windll.gdi32;dwm=ctypes.windll.dwmapi
        user.GetDC.restype=ctypes.c_void_p;g.CreateCompatibleDC.argtypes=[ctypes.c_void_p];g.CreateCompatibleDC.restype=ctypes.c_void_p;g.CreateCompatibleBitmap.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int];g.CreateCompatibleBitmap.restype=ctypes.c_void_p
        g.SelectObject.argtypes=[ctypes.c_void_p,ctypes.c_void_p];g.SelectObject.restype=ctypes.c_void_p;g.BitBlt.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_void_p,ctypes.c_int,ctypes.c_int,wintypes.DWORD]
        g.GetDIBits.argtypes=[ctypes.c_void_p,ctypes.c_void_p,wintypes.UINT,wintypes.UINT,ctypes.c_void_p,ctypes.c_void_p,wintypes.UINT];g.DeleteObject.argtypes=[ctypes.c_void_p];g.DeleteDC.argtypes=[ctypes.c_void_p];user.ReleaseDC.argtypes=[ctypes.c_void_p,ctypes.c_void_p]
        x,y,w,h=self.rect;screen=user.GetDC(None);dc=g.CreateCompatibleDC(screen);bitmap=g.CreateCompatibleBitmap(screen,w,h);old=g.SelectObject(dc,bitmap);info=BitmapInfo();info.size=40;info.width=w;info.height=-h;info.planes=1;info.bits=32;buf=ctypes.create_string_buffer(w*h*4)
        try:
            self.ready.set()
            for _ in range(45):
                hr=dwm.DwmFlush()
                if hr:raise RuntimeError('DwmFlush refused: '+str(hr))
                stamp=time.perf_counter()
                if not g.BitBlt(dc,0,0,w,h,screen,x,y,0x00CC0020|0x40000000):raise RuntimeError('BitBlt refused')
                g.SelectObject(dc,old)
                if not g.GetDIBits(dc,bitmap,0,h,buf,ctypes.byref(info),0):raise RuntimeError('GetDIBits refused')
                g.SelectObject(dc,bitmap)
                self.frames.append((stamp,bytes(buf)))
        except Exception as ex:self.error=str(ex)
        finally:g.SelectObject(dc,old);g.DeleteObject(bitmap);g.DeleteDC(dc);user.ReleaseDC(None,screen)
    def finish(self,after,folder,prefix,sample):
        self.thread.join(4)
        if self.error:raise RuntimeError(self.error)
        selected=[f for f in self.frames if f[0]>=after][:10]
        if len(selected)!=10:raise RuntimeError('fewer than ten compositor frames after release')
        out=[];x,y,w,h=self.rect
        for k,(stamp,raw) in enumerate(selected):
            im=Image.frombytes('RGB',(w,h),raw,'raw','BGRX');path=folder/f'{prefix}-frame{k:02}.png';im.save(path)
            if path.stat().st_size>=300000:raise RuntimeError('frame exceeds evidence limit')
            out.append({'millisecondsAfterRelease':round((stamp-after)*1000,2),'capture':path.name,'sample':im.getpixel(sample)})
        return out
