
import ctypes, os, tempfile, shutil, time
from ctypes import wintypes
k=ctypes.WinDLL("kernel32", use_last_error=True)
k.CreateFileW.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
k.CreateFileW.restype=wintypes.HANDLE
def test(path,label):
    ctypes.set_last_error(0)
    h=k.CreateFileW(path,0xC0000000,7,None,3,0,None)
    err=ctypes.get_last_error()
    print(label, path, "handle", h, "err", err)
    if h and h!=wintypes.HANDLE(-1).value: k.CloseHandle(h)
OUTW=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\unpack"
tmpfile=os.path.join(tempfile.gettempdir(),"ordr_test.bin")
open(tmpfile,"wb").write(b"x"*100000)
test(tmpfile,"temp")
test(r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_test.mpq","workspace_mpq")
test(os.path.join(OUTW,"_t.bin") if os.path.exists(os.path.join(OUTW,"_t.bin")) else (open(os.path.join(OUTW,"_t.bin"),"wb").write(b"y"*1000) or os.path.join(OUTW,"_t.bin")),"workspace_out")
copy2=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_archive_copy.w3x"
import ctypes as c
# who locks? try rename which fails if locked
try:
    os.rename(copy2, copy2+".tmp"); os.rename(copy2+".tmp", copy2); print("rename ok")
except Exception as e: print("rename err", e)
