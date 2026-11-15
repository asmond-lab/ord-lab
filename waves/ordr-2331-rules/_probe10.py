
import ctypes, os
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
MAP=r"C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x"
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]; s.SFileOpenArchive.restype=ctypes.c_bool
s.SFileHasFile.argtypes=[H, ctypes.c_wchar_p]; s.SFileHasFile.restype=ctypes.c_bool
h=H(); ctypes.set_last_error(0)
r=s.SFileOpenArchive(MAP,0,0,ctypes.byref(h))
print("open",r,hex(h.value or 0),"err",ctypes.get_last_error())
if h.value:
    for n in ["war3map.j","war3map.wts","war3map.w3i"]:
        print(n, s.SFileHasFile(h,n), "err", ctypes.get_last_error())
