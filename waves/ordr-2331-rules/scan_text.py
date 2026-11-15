import ctypes
import shutil
from pathlib import Path

dll = ctypes.WinDLL(r"C:\Users\123\Downloads\lib\StormLib.dll")
open_archive = dll.SFileOpenArchive
open_archive.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.c_void_p)]
open_archive.restype = ctypes.c_int
has_file = dll.SFileHasFile
has_file.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
has_file.restype = ctypes.c_int
extract = dll.SFileExtractFile
extract.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_wchar_p, ctypes.c_uint32]
extract.restype = ctypes.c_int
close_archive = dll.SFileCloseArchive
close_archive.argtypes = [ctypes.c_void_p]

root = Path(r"C:\Users\123\OmO Projects\ord-lab\waves\ordr-2331-rules")
obf = root / "unpack" / "obf"
if obf.exists():
    shutil.rmtree(obf, ignore_errors=True)
obf.mkdir(parents=True, exist_ok=True)
progress = root / "unpack" / "scan-progress.txt"
found_path = root / "unpack" / "jass-found.txt"
done_path = root / "unpack" / "scan-done.txt"

handle = ctypes.c_void_p()
open_archive(str(root / "map.w3x"), 0, 0, ctypes.byref(handle))
if not handle.value:
    progress.write_text("OPEN_FAIL\n", encoding="utf-8")
    done_path.write_text("OPEN_FAIL\n", encoding="utf-8")
    raise SystemExit(1)

markers = (b"function ", b"endfunction")
checked = 0
text_files = 0
for i in range(65536):
    name = f"File{i:08d}.xxx"
    if has_file(handle, name.encode("ascii")) != 1:
        continue
    dest = obf / name
    ok = extract(handle, name.encode("ascii"), str(dest), 0)
    if ok != 1 or not dest.exists():
        dest.unlink(missing_ok=True)
        continue
    data = dest.read_bytes()
    sample = data[:256]
    if not sample:
        dest.unlink(missing_ok=True)
        continue
    printable = sum(32 <= b < 127 or b in (9, 10, 13) for b in sample)
    if printable < int(len(sample) * 0.7):
        dest.unlink(missing_ok=True)
        continue
    text_files += 1
    if all(m in data for m in markers):
        kept = root / "unpack" / "war3map-recovered.j"
        kept.write_bytes(data)
        found_path.write_text(f"{name} {len(data)}\n", encoding="utf-8")
        print(f"JASS_HIT {name} {len(data)}", flush=True)
        dest.unlink(missing_ok=True)
        break
    dest.unlink(missing_ok=True)
    checked += 1
    if checked % 20 == 0:
        progress.write_text(f"text={text_files} index={i}\n", encoding="utf-8")
else:
    print("SCAN_DONE no-jass", flush=True)

close_archive(handle)
done_path.write_text(f"text_files={text_files}\n", encoding="utf-8")
print("SCAN_DONE", flush=True)
