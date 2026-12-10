# RFC 0001. Export preflight

OxyConvert preflights add-on packages. OxyInspect brings the same read-only workflow to exported 3D assets and sprite atlases.

The first desktop build opens GLB or a PNG and JSON pair. File checks describe the bytes and declared metadata. Workflow checks describe requirements explicitly selected by the user. This lets a valid unskinned garment pass its normal checks while the same asset fails the Rigged character preset.

The core parses only selected local inputs and never resolves paths from asset metadata. The desktop runs decoding on a background worker and owns preview textures and playback. Link a sheet by an explicit selection or a same-stem file beside the selected file. Preserve frame order and reconstruct trim placement inside the full source canvas.

The initial GLB inspection uses focused Rust checks. Khronos validation is independent and can be run on fixtures during development. 3D rendering and packaged distribution through OxyStudio are outside the first build.
