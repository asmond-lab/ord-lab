
import ctypes, os, shutil, time
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
MAP=r"C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x"
W=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules"
c1=os.path.join(W,"_c1.w3x"); c2=os.path.join(W,"m.w3x")
shutil.copyfile(MAP,c1); shutil.copyfile(MAP,c2)
print("copies", os.path.getsize(c1), os.path.getsize(c2))
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]; s.SFileOpenArchive.restype=ctypes.c_bool
s.SFileHasFile.argtypes=[H, ctypes.c_wchar_p]; s.SFileHasFile.restype=ctypes.c_bool
for path in [c1,c2]:
    for flags in [0,0x100]:
        h=H(); ctypes.set_last_error(0)
        r=s.SFileOpenArchive(path,0,flags,ctypes.byref(h))
        e=ctypes.get_last_error()
        hv=s.SFileHasFile(h,"war3map.wts") if h.value else None
        print(os.path.basename(path),"flags",hex(flags),"open",r,hex(h.value or 0),"err",e,"has_wts",hv,"err2",ctypes.get_last_error())
