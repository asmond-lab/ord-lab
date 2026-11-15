
import ctypes, os, tempfile
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
TMP=os.path.join(tempfile.gettempdir(),"ordr2331.w3x")
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=ctypes.c_bool
s.SFileHasFile.argtypes=[H, ctypes.c_wchar_p]; s.SFileHasFile.restype=ctypes.c_bool
s.SFileOpenFileEx.argtypes=[H, ctypes.c_wchar_p, wintypes.DWORD, ctypes.POINTER(H)]; s.SFileOpenFileEx.restype=ctypes.c_bool
s.SFileGetFileSize.argtypes=[H, ctypes.POINTER(wintypes.DWORD)]; s.SFileGetFileSize.restype=wintypes.DWORD
s.SFileCloseFile.argtypes=[H]; s.SFileCloseFile.restype=ctypes.c_bool
s.SFileCloseArchive.argtypes=[H]; s.SFileCloseArchive.restype=ctypes.c_bool
h=H(); ctypes.set_last_error(0)
ok=s.SFileOpenArchive(TMP,0,0,ctypes.byref(h))
print("open",ok,hex(h.value or 0),"err",ctypes.get_last_error())
if h.value:
    for n in ["war3map.wts","war3map.w3i","no_such.xyz"]:
        print("has",n,s.SFileHasFile(h,n),"err",ctypes.get_last_error())
    hf=H()
    r=s.SFileOpenFileEx(h,"war3map.wts",0,ctypes.byref(hf))
    print("openfile",r,hex(hf.value or 0),"err",ctypes.get_last_error())
    if hf.value:
        hi=wintypes.DWORD()
        sz=s.SFileGetFileSize(hf,ctypes.byref(hi))
        print("size",sz,"hi",hi.value)
        s.SFileCloseFile(hf)
    s.SFileCloseArchive(h)
