
import ctypes, os
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
NEW=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_test.mpq"
COPY=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_archive_copy.w3x"
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileCreateArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileCreateArchive.restype=wintypes.BOOL
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=wintypes.BOOL
if os.path.exists(NEW): os.remove(NEW)
h=H(); ctypes.set_last_error(0)
r=s.SFileCreateArchive(NEW,0,0x4000,ctypes.byref(h))  # MPQ_CREATE_ARCHIVE_V1
print("create",r,hex(h.value or 0),"err",ctypes.get_last_error())
if h.value:
    import kernel32
    h=H(); ctypes.set_last_error(0)
    r=s.SFileOpenArchive(NEW,0,0,ctypes.byref(h))
    print("reopen",r,hex(h.value or 0),"err",ctypes.get_last_error())
# open copy as ANSI path
s.SFileOpenArchive.argtypes=[ctypes.c_char_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
h=H(); ctypes.set_last_error(0)
r=s.SFileOpenArchive(COPY.encode(),0,0,ctypes.byref(h))
print("ansi_open",r,hex(h.value or 0),"err",ctypes.get_last_error())
