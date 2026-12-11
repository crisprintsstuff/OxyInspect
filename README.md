# OxyInspect

Check GLB, OBJ, and STL models and OxyPixel or OxyPack sprite sheets before handing them off. OxyInspect runs locally and opens exports read-only.

![OxyInspect showing an OxyPack atlas, selected frame and animation controls](docs/images/atlas-preview.png)

## Install

Choose a package from [GitHub Releases](https://github.com/crisprintsstuff/OxyInspect/releases). Windows has a setup executable and portable ZIP. macOS has a universal DMG. Linux x86-64 has a portable tarball and a Flatpak bundle. Each release includes SHA-256 checksums.

In OxyStudio, the Tools tab supports managed installation from the Windows setup, macOS DMG, or Linux tarball. Install the Flatpak bundle directly with `flatpak install --user ./OxyInspect-0.0.1-linux-x86_64.flatpak`.

## Open an export

- Drop one `.glb`, `.obj`, or `.stl` into the window or use **Open files**. Review the counts, dimensions, and findings. GLB also shows required extensions and offers **Rigged character** and **Garment** check presets.
- Drop a sprite atlas PNG and its JSON together. If both files sit next to each other with the same stem, you can open either one. For different names, select both or use **Choose matching file**. Frame boxes are selectable. Choose an animation tag and press **Play**, or select a frame from the list.
- Use **Copy report** to share the summary and findings as text. The start screen includes both sample exports.

## Workspace

Open files from **File → Open files…**, with **Ctrl+O** on Windows and Linux or **⌘O** on macOS. In a narrow window the atlas stays full-width above the frame controls. Use **Tab** to move between controls and **Enter** to activate a focused control. The window size, frame-box setting, and GLB check preset are kept locally. **View → Reset layout** restores their defaults.

## Build

Use the pinned Rust toolchain through rustup. On Linux the window uses a desktop session and OpenGL. The file picker uses the desktop portal. Drag-and-drop and startup paths are also available.

```sh
cargo run --locked
cargo run --locked -- assets/triangle.glb
cargo run --locked -- assets/hover-atlas.png assets/hover-atlas.json
cargo build --locked --profile dist
```

The initial desktop build was exercised on Linux. The CI workflow covers Linux, Windows and macOS.

## What the checks cover

- GLB checks cover the container, embedded buffer length, buffer-view and selected index references, basic mesh and skin structure, and external-resource references. Counts come from mesh definitions and declared accessors. Scene size is an estimate from transformed POSITION bounds in the default scene, or the first scene when no default is set. It uses the exported rest geometry. Required extensions are reported to help with target compatibility. For full conformance validation, see the independent Khronos check in [CONTRIBUTING.md](CONTRIBUTING.md).
- OBJ checks vertex coordinates and polygon indices, including relative indices. It reports UV coverage and notes references to an MTL file. Its triangle count estimates the result of triangulating each polygon. STL checks binary and ASCII exports and flags zero-area triangles. OBJ and STL dimensions use file units, and both formats have a 512 MiB limit.
- The sprite preview supports the OxyPixel frame array and the OxyPack frame map, including trimmed frames and all four tag directions. It checks image dimensions, frame and trim bounds, and tag ranges. It can catch a mismatch in names or dimensions, while same-size sheets still need a visual check. Sprite sheets with individual rotated frames are flagged. Preview limits are 16,384 px per side, 32 megapixels, and 20,000 frames or tags.
- The GLB limit is 512 MiB with up to 32 MiB of JSON metadata. External references are reported without being opened. OxyInspect does not send file contents over the network.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the checks and contribution workflow. Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
