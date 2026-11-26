# PAULGA Vector app icon

The PAULGA mark: a white "P" built from rounded bars on a black square. It replaces the engraved
dragon of the original project (VectorCraft) in this fork.

**Provenance:** PAULGA's own artwork, supplied by the fork owner. `paulga-logo.svg` is the mark as
PAULGA publishes it; the other files are the same mark at the sizes this repository needs, copied
from the PAULGA CAD fork's rendered icon set. Licence: see `LICENSE.txt` (a PAULGA brand asset, not
under the code's MIT OR Apache-2.0 licence).

## Files

| File | What | Used by |
|---|---|---|
| `paulga-logo.svg` | the mark, as supplied | source |
| `vectorcraft.svg`, `vectorcraft-small.svg` | the mark, without the export tool's comment and layer id | `hicolor/scalable` |
| `vectorcraft-1024.png` | full tile, 1024 px | docs, store listings |
| `vectorcraft-macos-512.png` | 512 px | runtime Dock icon (`apps/vectorcraft/src/main.rs`) |
| `vectorcraft.icns` | macOS icon set | `packaging/macos/package.sh`, `cargo xtask bundle` |
| `vectorcraft.ico` | Windows icon, 16 to 256 px | `apps/vectorcraft/build.rs` (embedded in the `.exe`) |
| `hicolor/<size>/apps/ai.storyteller.vectorcraft.png` | Linux theme icons, 16 to 512 px; the 256 one is also the runtime icon on Windows and Linux, the 128 one the brand mark in the app bar and About box (`crates/ui-egui/src/brand.rs`) | `packaging/linux/ai.storyteller.vectorcraft.desktop` |
| `hicolor/scalable/apps/ai.storyteller.vectorcraft.svg` | Linux scalable icon | as above |
| `vectorcraft-nightly.png` | the full tile with a deeper field, 1024 px | the Nightly feed's art (`packaging/nightly-icons.py`) |
| `vectorcraft-nightly-1024.png` | the same tile with Apple's margin, 1024 px | the Nightly `.app` master |
| `vectorcraft-nightly.ico` | Windows icons for the Nightly executable, 16 to 256 px | `apps/vectorcraft/build.rs` when built for `nightly-v1` |
| `vectorcraft-nightly.icns` | macOS icon set for the Nightly `.app`, 16 to 1024 px | `packaging/macos/nightly.sh` |

The file names keep the original project's names and application id, so the build and the
packaging scripts find them unchanged.

## How it reaches each OS

- **macOS:** the app sets the Dock / app-switcher icon at runtime (`ViewportBuilder::with_icon`); the
  `.app` carries `vectorcraft.icns`.
- **Windows:** `build.rs` embeds `vectorcraft.ico` and VERSIONINFO with `winresource` (taskbar, Start
  menu, Explorer, Alt-Tab); the runtime icon covers the title bar.
- **Linux:** install `packaging/linux/ai.storyteller.vectorcraft.desktop` to `share/applications/` and
  `hicolor/` to `share/icons/`. The app sets its Wayland app ID / X11 class to
  `ai.storyteller.vectorcraft`, so the dock matches the window to the launcher.

## Regenerate

`packaging/icons.sh` was written for the original 512-unit artwork (it widens a `0 0 512 512`
viewBox for the macOS margin) and stops with an error on this mark, whose viewBox is `0 0 160 160`.
To change the icon, render the new mark to the PNG sizes above and rebuild the `.ico`
(`cargo xtask ico`) and the `.icns` (`iconutil`, macOS).

The Nightly art (`vectorcraft-nightly*`) comes unchanged from upstream.
