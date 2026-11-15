
import ctypes, os, sys
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
MAP=r"C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x"
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=wintypes.BOOL
h=H()
r=s.SFileOpenArchive(MAP,0,0,ctypes.byref(h))
print("ret",r,"handle",h.value,"err",ctypes.get_last_error())
print("hasfile", s.SFileHasFile(h,"war3map.wts") if h.value else "nohandle")
