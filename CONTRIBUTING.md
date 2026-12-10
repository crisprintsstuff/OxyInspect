# Contributing to OxyInspect

## Build and check

Install Rust via rustup. The pinned toolchain includes Clippy and rustfmt. On Linux, use a working X11 or Wayland session with OpenGL. File dialogs use the desktop portal.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
cargo build --locked
```

Run the application and exercise any changed desktop control. The built-in GLB and sprite sheet samples are available from the start screen. Include a screenshot for visual changes. When changing GLB interoperability, check valid fixtures with the independent Khronos validator using Node.js.

```sh
npm ci --prefix tools/validate-gltf
node tools/validate-gltf/validate.mjs assets/triangle.glb
```

## Pull requests

Use a feature branch and open a focused PR against main. Sign off commits with `git commit -s` under the [Developer Certificate of Origin](https://developercertificate.org/). Explain the reason for the change and record the platforms, files and interactions verified. Keep the README and changelog current. Record significant format or workflow design changes in `docs/rfcs/`.

Use public specifications and original project fixtures for interoperability. Keep third-party assets out of the repository unless their licenses allow redistribution. Record sources and attribution in [docs/PROVENANCE.md](docs/PROVENANCE.md). Contributions are licensed under MIT or Apache-2.0 at your option.

## Releases

Prepare a release PR with a semantic version, updated `Cargo.toml` and `Cargo.lock`, changelog, README as needed, and notes in `docs/releases/v<version>.md`. Verify CI and rehearse the intended packages with SHA-256 checksums before asking for review. When packaging is added, document the supported platforms and exact artifacts in the release notes. The maintainer merges, tags the merged release commit on main, and publishes the matching GitHub release. Mark alpha and beta versions as prereleases.
