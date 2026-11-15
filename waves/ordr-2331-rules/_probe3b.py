
import ctypes, os
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
NEW=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_test.mpq"
COPY=r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules\_archive_copy.w3x"
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
s.SFileOpenArchive.argtypes=[ctypes.c_wchar_p, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(H)]
s.SFileOpenArchive.restype=wintypes.BOOL
print("test.mpq exists", os.path.exists(NEW), os.path.getsize(NEW) if os.path.exists(NEW) else 0)
h=H(); ctypes.set_last_error(0)
r=s.SFileOpenArchive(NEW,0,0,ctypes.byref(h))
print("reopen new",r,hex(h.value or 0),"err",ctypes.get_last_error())
h=H(); ctypes.set_last_error(0)
r=s.SFileOpenArchive(COPY,0,0,ctypes.byref(h))
print("open copy",r,hex(h.value or 0),"err",ctypes.get_last_error())
