
import ctypes, os, tempfile
from ctypes import wintypes
DLL=r"C:\Users\123\Downloads\lib\StormLib.dll"
TMP=os.path.join(tempfile.gettempdir(),"ordr2331.w3x")
s=ctypes.WinDLL(DLL, use_last_error=True)
H=ctypes.c_void_p
for fn,args,rt in [
 ("SFileOpenArchive",[ctypes.c_wchar_p,wintypes.DWORD,wintypes.DWORD,ctypes.POINTER(H)],ctypes.c_bool),
 ("SFileHasFile",[H,ctypes.c_wchar_p],ctypes.c_bool),
 ("SFileGetMaxFileCount",[H],wintypes.DWORD),
]:
    f=getattr(s,fn); f.argtypes=args; f.restype=rt
class SFILE_FIND_DATA(ctypes.Structure):
    _fields_=[("cFileName",ctypes.c_char*1024),("szPlainName",ctypes.c_char_p),("dwHashIndex",wintypes.DWORD),("dwBlockIndex",wintypes.DWORD),("dwFileSize",wintypes.DWORD),("dwFileFlags",wintypes.DWORD),("dwCompSize",wintypes.DWORD),("dwFileTimeLo",wintypes.DWORD),("dwFileTimeHi",wintypes.DWORD),("lcLocale",wintypes.DWORD)]
s.SFileFindFirstFile.argtypes=[H,ctypes.c_char_p,ctypes.POINTER(SFILE_FIND_DATA)]; s.SFileFindFirstFile.restype=H
s.SFileFindNextFile.argtypes=[H,ctypes.POINTER(SFILE_FIND_DATA)]; s.SFileFindNextFile.restype=ctypes.c_bool
h=H(); ctypes.set_last_error(0)
print("open", s.SFileOpenArchive(TMP,0,0,ctypes.byref(h)), hex(h.value or 0), ctypes.get_last_error())
if h.value:
    print("maxfiles", s.SFileGetMaxFileCount(h), "err", ctypes.get_last_error())
    print("hasj", s.SFileHasFile(h,"war3map.j"), "err", ctypes.get_last_error())
    fd=SFILE_FIND_DATA(); ctypes.set_last_error(0)
    fh=s.SFileFindFirstFile(h,b"*",ctypes.byref(fd))
    print("findfirst", hex(fh or 0), "err", ctypes.get_last_error(), fd.cFileName)
    if fh:
        n=0
        while s.SFileFindNextFile(fh,ctypes.byref(fd)) and n<5:
            print("  found", fd.cFileName); n+=1
