"""Check the packaged files and load each cursor through Windows without applying it."""
import ctypes as ct
import struct
import zipfile
from ctypes import wintypes as wt
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class IconInfo(ct.Structure):
    _fields_ = [("icon", wt.BOOL), ("x", wt.DWORD), ("y", wt.DWORD),
                ("mask", wt.HBITMAP), ("color", wt.HBITMAP)]


user, gdi = ct.windll.user32, ct.windll.gdi32
user.LoadImageW.restype = wt.HANDLE
user.LoadImageW.argtypes = [wt.HINSTANCE, wt.LPCWSTR, wt.UINT, ct.c_int, ct.c_int, wt.UINT]
user.GetIconInfo.argtypes = [wt.HANDLE, ct.POINTER(IconInfo)]
user.DestroyCursor.argtypes = [wt.HANDLE]
gdi.DeleteObject.argtypes = [wt.HANDLE]


def check(path, data, original=None):
    frames = [data]
    if path.suffix == ".ani":
        assert data[:4] == b"RIFF" and data[8:16] == b"ACONanih" and data[64:68] == b"fram"
        assert len(data) == struct.unpack_from("<I", data, 4)[0] + 8
        count, steps, _, _, _, _, ticks, flags = struct.unpack_from("<8I", data, 24)
        assert count == steps and ticks > 0 and flags == 1
        frames, pos = [], 68
        for _ in range(count):
            tag, length = struct.unpack_from("<4sI", data, pos)
            assert tag == b"icon"
            frames.append(data[pos + 8:pos + 8 + length])
            pos += 8 + length + length % 2
        assert len(set(frames)) > 1 and pos == len(data)
    sizes = (80, 64, 48, 40, 32) if len(frames) > 1 else (128, 96, 80, 64, 56, 48, 40, 32)
    header = 6 + 16 * len(sizes)
    pos = 76 if path.suffix == ".ani" else 0
    if original is not None:
        assert len(data) == len(original) and data[:pos] == original[:pos]
    for frame in frames:
        assert struct.unpack_from("<3H", frame) == (0, 2, len(sizes))
        assert frame[:header] == frames[0][:header], "Inconsistent animation hotspots"
        if original is not None:
            assert frame[:header] == original[pos:pos + header], "Shadow changed geometry"
        for i, n in enumerate(sizes):
            w, h, x, y, length, off = struct.unpack_from("<BB2xHHII", frame, 6 + i * 16)
            assert n == w == h and x < n and y < n and off + length <= len(frame)
            assert struct.unpack_from("<IIIHH", frame, off) == (40, n, n * 2, 1, 32)
            alpha = frame[off + 43:off + 40 + n*n*4:4]
            assert any(alpha)
            if original is not None:
                base = original[pos + off + 43:pos + off + 40 + n*n*4:4]
                assert sum(alpha) > sum(base) and all(a >= b for a, b in zip(alpha, base))
                assert alpha[:n] == base[:n] and alpha[-n:] == base[-n:]
                assert alpha[::n] == base[::n] and alpha[n-1::n] == base[n-1::n]
            if frame is not frames[0]:
                continue
            handle = user.LoadImageW(None, str(path), 2, n, n, 0x10)
            assert handle, (path, n)
            info = IconInfo()
            try:
                assert user.GetIconInfo(handle, ct.byref(info))
                assert not info.icon and (info.x, info.y) == (x, y), (path, n, info.x, info.y, x, y)
            finally:
                gdi.DeleteObject(info.color)
                gdi.DeleteObject(info.mask)
                user.DestroyCursor(handle)
        pos += len(frame) + len(frame) % 2 + 8
    return len(sizes), len(frames) * len(sizes)


with zipfile.ZipFile(ROOT / "macOS-Cursors-Windows.zip") as plain, \
        zipfile.ZipFile(ROOT / "macOS-Cursors-Windows-Shadow.zip") as shadow:
    assert plain.namelist() == shadow.namelist() and "LICENSE.txt" not in plain.namelist()
    for folder, package in (("windows", plain), ("windows-shadow", shadow)):
        count = loads = bitmaps = 0
        for name in package.namelist():
            path = ROOT / "cursor" / folder / name
            data = package.read(name)
            assert data == path.read_bytes()
            if path.suffix in (".cur", ".ani"):
                native, images = check(path, data, plain.read(name) if package is shadow else None)
                loads += native
                bitmaps += images
                count += 1
        print(f"{folder}: verified {count} cursors, {loads} native loads, {bitmaps} bitmaps")
