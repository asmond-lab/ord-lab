
import ctypes, os, tempfile
from ctypes import wintypes
k=ctypes.WinDLL("kernel32", use_last_error=True)
k.CreateFileW.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
k.CreateFileW.restype=wintypes.HANDLE
TMP=os.path.join(tempfile.gettempdir(),"ordr2331.w3x")
for label,acc,share in [("rw_share_all",0xC0000000,7),("r_share_all",0x80000000,7),("rw_0",0xC0000000,0)]:
    ctypes.set_last_error(0)
    h=k.CreateFileW(TMP,acc,share,None,3,0,None)
    print(label,h,ctypes.get_last_error())
    if h and h!=wintypes.HANDLE(-1).value: k.CloseHandle(h)
# check first bytes of file
with open(TMP,"rb") as f: print("head", f.read(16).hex())
