
import ctypes, os, time
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
PATH=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_archive_copy.w3x"
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=wintypes.BOOL
for i in range(8):
    h=H(); ctypes.set_last_error(0)
    r=s.SFileOpenArchive(PATH,0,0,ctypes.byref(h))
    print(i,"ret",r,"handle",hex(h.value or 0),"err",ctypes.get_last_error(),flush=True)
    if h.value:
        s.SFileHasFile.argtypes=[H, ctypes.c_wchar_p]; s.SFileHasFile.restype=wintypes.BOOL
        print("has wts",int(s.SFileHasFile(h,"war3map.wts")),"err",ctypes.get_last_error())
        break
    time.sleep(1)
