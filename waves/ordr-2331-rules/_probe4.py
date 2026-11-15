
import ctypes, os
from ctypes import wintypes
COPY=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_archive_copy.w3x"
k=ctypes.WinDLL("kernel32", use_last_error=True)
k.CreateFileW.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
k.CreateFileW.restype=wintypes.HANDLE
for label,acc,share in [("rw/share_rw",0xC0000000,3),("rw/share_all",0xC0000000,7),("r/share_all",0x80000000,7)]:
    ctypes.set_last_error(0)
    h=k.CreateFileW(COPY,acc,share,None,3,0,None)
    print(label, h, ctypes.get_last_error())
    if h and h!=wintypes.HANDLE(-1).value: k.CloseHandle(h)
