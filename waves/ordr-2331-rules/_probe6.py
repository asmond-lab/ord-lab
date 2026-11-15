
import ctypes, os, shutil, tempfile, time, hashlib
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
MAP=r"C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x"
TMP=os.path.join(tempfile.gettempdir(),"ordr2331.w3x")
t=time.time(); shutil.copyfile(MAP,TMP); print("copy", round(time.time()-t,2), os.path.getsize(TMP))
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=wintypes.BOOL
h=H(); ctypes.set_last_error(0)
r=s.SFileOpenArchive(TMP,0,0,ctypes.byref(h))
print("open",r,hex(h.value or 0),"err",ctypes.get_last_error())
if h.value:
    s.SFileHasFile.argtypes=[H, ctypes.c_wchar_p]; s.SFileHasFile.restype=wintypes.BOOL
    print("has wts", int(s.SFileHasFile(h,"war3map.wts")), "has bogus", int(s.SFileHasFile(h,"no_such_file.xyz")))
