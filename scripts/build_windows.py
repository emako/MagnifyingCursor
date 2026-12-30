# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10", "resvg-py>=0.6"]
# ///
"""Build the Windows cursor set and its offline gallery from the exported SVGs."""

import base64
import io
import json
import struct
import zipfile
from functools import cache
from pathlib import Path

import resvg_py
from PIL import Image, ImageChops, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
SIZES = (128, 96, 80, 64, 56, 48, 40, 32)
# Keep animated CUR chunks small enough for Windows LoadImageW.
ANI_SIZES = (80, 64, 48, 40, 32)
SCALE = 12  # supersampled pixels per source point

# Mouse Properties stores the 17 roles in this order.
SCHEME = (
    "arrow", "help", "busybutclickable", "busy", "cross", "ibeamhorizontal",
    "pen", "notallowed", "resizenorthsouth", "resizeeastwest", "resizenorthwestsoutheast",
    "resizenortheastsouthwest", "move", "up", "pointinghand", "pin", "person",
)
EXTRAS = (
    "copy", "openhand", "closedhand", "contextualmenu", "makealias", "poof", "zoomin",
    "zoomout", "cell", "ibeamvertical", "screenshotselection", "screenshotwindow",
    "countinguphand", "countingdownhand", "countingupandownhand", "resizeleft",
    "resizeright", "resizeup", "resizedown", "resizeleftright", "resizeupdown",
    "resizenorth", "resizesouth", "resizewest", "resizeeast", "resizenortheast",
    "resizenorthwest", "resizesoutheast", "resizesouthwest",
)

# Additional Windows shapes. Pin and person overlay the arrow.
SUPPLEMENTS = {
    "pen": ((3, 21), """
        <path d="M3 21l1.5-6L17 2.5q1.5-1.5 3 0l1.5 1.5q1.5 1.5 0 3L9 19.5Z"/>
        <path d="M5.5 15.5l3 3m7-13 3 3" fill="none" stroke="white" stroke-width="1.4"/>"""),
    "up": ((12, 3), '<path d="M12 2 3.5 13H9.5V22H14.5V13H20.5Z"/>'),
    "pin": ((5, 5), """
        <path d="M18 23Q12.5 17 12.5 13A5.5 5.5 0 1 1 23.5 13Q23.5 17 18 23Z"/>
        <circle cx="18" cy="13" r="2" fill="white"/>"""),
    "person": ((5, 5), """
        <circle cx="18" cy="12" r="3.4"/>
        <path d="M12 21Q12 16.5 18 16.5T24 21Q24 23 22 23H14Q12 23 12 21Z"/>"""),
}


def render(svg):
    raw = resvg_py.svg_to_bytes(svg_string=svg, zoom=SCALE, skip_system_fonts=True)
    return Image.open(io.BytesIO(raw)).convert("RGBA")


def artwork(name, sources):
    if name in SUPPLEMENTS:
        hot, paths = SUPPLEMENTS[name]
        badge = render(f'<svg xmlns="http://www.w3.org/2000/svg" width="28" height="26">'
                       f'<g stroke="white" stroke-width="2" stroke-linejoin="round">'
                       f'{paths}</g>{paths}</svg>')
        if name in ("pin", "person"):
            arrow = render((ROOT / "svg/arrow.svg").read_text("utf8"))
            arrow.alpha_composite(badge)
            badge = arrow
        return [badge], hot, 0

    source = "busybutclickable" if name == "busy" else name
    meta = sources[source]
    count = meta.get("frames", 1)
    frames = []
    for i in range(count):
        stem = source if count == 1 else f"{source}-{i + 1:02}"
        svg = (ROOT / "svg" / f"{stem}.svg").read_text("utf8")
        if name == "busy":
            # A rectangular crop would include the white tip of the adjacent arrow.
            svg = ('<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18">'
                   '<defs><clipPath id="wheel"><circle cx="9" cy="9" r="9.05"/></clipPath></defs>'
                   f'<g clip-path="url(#wheel)"><g transform="translate(-5 -17)">{svg}</g></g></svg>')
        frames.append(render(svg))
    return frames, (9, 9) if name == "busy" else meta["hotspot"], round(meta.get("frameDuration", 0) * 60)


def bitmap(im):
    """Bottom-up BGRA XOR bitmap, followed by DWORD-aligned 1-bit AND rows."""
    n = im.width
    pixels = im.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
    mask = pixels.getchannel("A").point(lambda a: 255 if a == 0 else 0, "1")
    data = pixels.tobytes("raw", "BGRA") + mask.tobytes("raw", "1", ((n + 31) // 32) * 4)
    return struct.pack("<IiiHH6I", 40, n, n * 2, 1, 32, 0, len(data), 0, 0, 0, 0) + data


@cache
def edge_fade(n):
    # Fade shadows into tight margins without shifting the artwork or its hotspot.
    ramp = Image.new("L", (n, 1))
    ramp.putdata([round(255 * min(1, min(i, n - 1 - i) / (n * .055))) for i in range(n)])
    horizontal = ramp.resize((n, n))
    return ImageChops.multiply(horizontal, horizontal.transpose(Image.Transpose.TRANSPOSE))


def with_shadow(canvas):
    n = canvas.width
    alpha = canvas.getchannel("A")
    shadow = Image.new("L", canvas.size)
    for offset, radius, opacity in ((.04, .044, .30), (.016, .018, .26)):
        layer = Image.new("L", canvas.size)
        layer.paste(alpha, (0, round(n * offset)))
        blur = layer.filter(ImageFilter.GaussianBlur(n * radius))
        shadow = ImageChops.screen(shadow, blur.point(lambda a: a * opacity))
    underlay = Image.new("RGBA", canvas.size)
    underlay.putalpha(ImageChops.multiply(shadow, edge_fade(n)))
    return Image.alpha_composite(underlay, canvas)


def make_cur(frame, box, hot, sizes, shadow):
    left, top, right, bottom = box
    w, h = right - left, bottom - top
    cropped = frame.crop(box)
    entries = bytearray(struct.pack("<HHH", 0, 2, len(sizes)))
    images = bytearray()
    for n in sizes:
        # Discard the unused macOS shadow margins and keep the entire animation aligned.
        scale = min(n / (24 * SCALE), (n - 2) / max(w, h))
        width, height = round(w * scale), round(h * scale)
        x, y = (n - width) // 2, (n - height) // 2
        hx = x + round((hot[0] * SCALE - left) * width / w)
        hy = y + round((hot[1] * SCALE - top) * height / h)
        assert 0 <= hx < n and 0 <= hy < n
        canvas = Image.new("RGBA", (n, n))
        canvas.paste(cropped.resize((width, height), Image.Resampling.BICUBIC), (x, y))
        data = bitmap(with_shadow(canvas) if shadow else canvas)
        offset = 6 + 16 * len(sizes) + len(images)
        entries.extend(struct.pack("<BBBBHHII", n, n, 0, 0, hx, hy, len(data), offset))
        images.extend(data)
    return bytes(entries + images)


def chunk(tag, data):
    return tag + struct.pack("<I", len(data)) + data + bytes(len(data) % 2)


def build(name, sources, shadow):
    frames, hot, ticks = artwork(name, sources)
    rows = list(zip(*(im.getbbox() for im in frames)))
    box = min(rows[0]), min(rows[1]), max(rows[2]), max(rows[3])
    curs = [make_cur(im, box, hot, ANI_SIZES if ticks else SIZES, shadow) for im in frames]
    count = len(curs)
    if count == 1:
        return ".cur", curs[0]
    assert ticks and len(set(curs)) > 1, name
    header = struct.pack("<9I", 36, count, count, 0, 0, 32, 1, ticks, 1)
    icons = b"".join(chunk(b"icon", cur) for cur in curs)
    return ".ani", chunk(b"RIFF", b"ACON" + chunk(b"anih", header) + chunk(b"LIST", b"fram" + icons))


def installer(files, scheme, folder):
    paths = ",".join(rf"%10%\Cursors\{folder}\{f}" for f in files)
    lines = [
        "[Version]", 'Signature="$Windows NT$"', "",
        "[DefaultInstall]", "CopyFiles=CursorFiles", "AddReg=CursorScheme", "",
        "[DestinationDirs]", rf"CursorFiles=10,Cursors\{folder}", "",
        "[CursorScheme]", rf'HKCU,"Control Panel\Cursors\Schemes","{scheme}",0x00000000,"{paths}"',
        "", "[CursorFiles]", *files, "",
    ]
    return "\r\n".join(lines).encode("ascii")


def package(sources, shadow):
    out = ROOT / "cursor" / ("windows-shadow" if shadow else "windows")
    scheme = "macOS 27 (Shadow)" if shadow else "macOS 27"
    folder = "macOS27Shadow" if shadow else "macOS27"
    filename = "macOS-Cursors-Windows-Shadow.zip" if shadow else "macOS-Cursors-Windows.zip"
    (out / "extras").mkdir(parents=True, exist_ok=True)
    records = []
    scheme_files = []
    archive = io.BytesIO()
    with zipfile.ZipFile(archive, "w") as z:
        def write(path, data):
            (out / path).write_bytes(data)
            z.writestr(zipfile.ZipInfo(path), data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)

        for name in SCHEME + EXTRAS:
            ext, data = build(name, sources, shadow)
            path = name + ext
            if name in SCHEME:
                scheme_files.append(path)
            else:
                path = "extras/" + path
            write(path, data)
            info = z.getinfo(path)
            records.append(dict(name=name, path=path,
                                start=archive.tell() - info.compress_size, length=info.compress_size))
        write("Install.inf", installer(scheme_files, scheme, folder))

    blob = archive.getvalue()
    (ROOT / filename).write_bytes(blob)
    print(f"Built {filename} with {len(records)} cursors and {len(scheme_files)} system roles")
    return dict(filename=filename, scheme=scheme, records=records, archive=base64.b64encode(blob).decode())


def main():
    sources = {c["name"]: c for c in json.loads((ROOT / "cursors.json").read_text("utf8"))["cursors"]}
    locales = json.loads((ROOT / "scripts/locales.json").read_text("utf8"))
    for lang, messages in locales.items():
        if messages.keys() != locales["en"].keys() or messages["cursors"].keys() != set(SCHEME + EXTRAS):
            raise ValueError(f"Incomplete gallery translation for {lang}")
    packs = {"plain": package(sources, False), "shadow": package(sources, True)}
    template = (ROOT / "scripts/gallery.html").read_text("utf8")
    icon = base64.b64encode((ROOT / "scripts/cursor-studio.svg").read_bytes()).decode()
    html = template.replace("__BRAND_ICON__", "data:image/svg+xml;base64," + icon)
    html = html.replace("__LOCALES__", json.dumps(locales, ensure_ascii=False).replace("</", r"<\/"))
    html = html.replace("__PACKS__", json.dumps(packs, ensure_ascii=False))
    (ROOT / "preview.html").write_text(html, encoding="utf8", newline="\n")


if __name__ == "__main__":
    main()
