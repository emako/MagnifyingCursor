# macOS Cursors

The current macOS system cursors as clean SVG and PNG, extracted from macOS 27 (`26A428`).

![All cursors](preview.png)

Most "macOS cursor" packs online are traced from old bitmaps, so their edges wobble and they still show the pre-Tahoe shapes. These files are converted straight from the vector PDFs that ship inside macOS, without any retracing, so the geometry is exactly Apple's and stays sharp at any size.

## Windows

**Recommended download for Windows x64 — `macos-cursors.exe`** in the release assets. This standalone installer includes both styles and works offline. Choose **No shadow** or **Shadow**, then **Install**. Clear **Apply selected style now** to register both schemes without changing your current pointers.

Run the EXE again to switch styles, restore your pre-installation pointers or uninstall. It saves both sets under `%LOCALAPPDATA%\macos-cursors` and registers them for the current user without elevation. The Cursor Studio schemes are independent of the INF schemes.

### Gallery and manual installation

Open [preview.html](preview.html) locally in a recent Edge or Chrome. Switch between **No shadow** and **Shadow** to compare the same cursor at the same size, zoom and animation frame. Both individual downloads and the full ZIP follow the selected version. The gallery works offline and supports light, dark and system themes.

The gallery follows your browser language by default. Use the globe menu to choose English, Simplified Chinese, Traditional Chinese or Japanese. Search matches filenames and cursor names across all four languages. Translations are stored in [scripts/locales.json](scripts/locales.json) and embedded at build time.

To install, extract each ZIP into a separate folder or use [cursor/windows/](cursor/windows/) and [cursor/windows-shadow/](cursor/windows-shadow/) directly. Right-click the desired `Install.inf` and choose **Install**. Open `main.cpl`, select **macOS 27** or **macOS 27 (Shadow)** under **Pointers**, then **Apply**. Both schemes can coexist. Each uses 17 pointers and includes 29 more in `extras/` for manual selection.

The shadow version composites two soft black shadows from each frame's alpha channel, preserving the original artwork position and hotspot. Turn off **Enable pointer shadow** in Mouse Properties when comparing the schemes to avoid adding a second shadow.

The Windows build renders the SVGs with a shared crop across animation frames and scales the hotspots from `cursors.json`. It adds pen, alternate select, location and person artwork, plus a standalone busy spinner taken from `busybutclickable`. Static cursors embed eight sizes from 32 to 128 px. Animations embed 32, 40, 48, 64 and 80 px frames.

Rebuild the files, ZIP and standalone gallery with `uv run scripts/build_windows.py`. Edit [scripts/gallery.html](scripts/gallery.html) to change the gallery template. On Windows, run `uv run --no-project scripts/check_windows.py` to check the archive, bitmaps and native cursor hotspots without applying the scheme.

### Build the installer

On Windows, install Rust for MSVC, Visual Studio C++ build tools and the Windows SDK. Place [fluent-gpui-components](https://github.com/emako/fluent-gpui-components/tree/281c28c4318e2d6d97966a4ec0e14c6e199541af) beside this repository. From this repository's root, run

```powershell
cargo test --release --locked --manifest-path installer/Cargo.toml
cargo rustc --release --locked --manifest-path installer/Cargo.toml -- -C target-feature=+crt-static
```

The build embeds the files in `cursor/` and localized pointer names from `scripts/locales.json` into `installer/target/release/macos-cursors.exe`. Tests use temporary files and a separate registry key. The Windows installer workflow builds a downloadable artifact on manual runs and prepares a draft release for version tags starting with `v`.

## What's inside

| Path | Contents |
| --- | --- |
| `svg/` | One SVG per cursor at its native size in points |
| `png/` | `name.png`, `name@2x.png`, `name@4x.png`, rendered from the original PDFs |
| `cursors.json` | Size, click point (hotspot) and animation info for every cursor |
| `scripts/` | The extractor, to regenerate everything from your own Mac |

Animated cursors (`busybutclickable`, `countinguphand`, `countingdownhand`, `countingupandownhand`) are exported frame by frame: `busybutclickable-01.svg` … `busybutclickable-15.svg`. `cursors.json` lists their frame count and duration.

### Hotspots

The hotspot is the point that actually clicks, in points from the top-left corner of the cursor. Place the cursor so that this point sits on the pointer position:

```js
const { width, height, hotspot: [x, y] } = cursors.find((cursor) => cursor.name === "pointinghand");
image.style.left = `${pointerX - x}px`;
image.style.top = `${pointerY - y}px`;
```

### Notes

- Sizes are in points, as macOS draws them. A 28 × 40 cursor includes the empty margin macOS keeps for the shadow.
- macOS adds a soft drop shadow at runtime. It is not part of the artwork, so these files have none.
- The one-direction resize cursors (`resizeeast`, `resizenorth`, …) show the blocked direction as a dimmed arrow. That is how macOS draws them.
- The arrow is not in the regular cursor folder; it comes from the Accessibility cursors, which macOS uses when you change the pointer colors.
- The spinning beachball is not stored as a vector in macOS, so it is not included.

## Regenerate

Requires macOS and Python 3.9+.

```sh
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
.venv/bin/python scripts/extract.py
```

The script reads the cursors from:

- `/System/Library/Frameworks/ApplicationServices.framework/.../HIServices.framework/.../Resources/cursors`
- `/System/Library/PrivateFrameworks/AccessibilitySupport.framework/.../AccessibilityFoundation.framework/.../Resources/Cursors-macOS16` (arrow)

Re-run it after a macOS update to pick up new artwork.

## License

The extraction scripts are MIT licensed, see [LICENSE](LICENSE).

The cursor artwork is the property of Apple Inc. It is provided here for reference, design mockups and screen-recording tools that recreate the system pointer. This project is not affiliated with or endorsed by Apple. macOS is a trademark of Apple Inc.
