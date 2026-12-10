# AGENTS.md

OxyInspect is a local, read-only Rust desktop utility for checking GLB, OBJ, and STL exports and previewing OxyPixel and OxyPack sprite sheets. Humans should start with [CONTRIBUTING.md](CONTRIBUTING.md).

- Work on a focused feature branch and open a pull request. Never push directly to main. Leave approvals, merges, tagging and publishing to the maintainer unless they explicitly authorize the specific action.
- Sign off each commit with `git commit -s` and explain why the change is needed.
- Keep the core in `src/lib.rs`, `src/glb.rs`, `src/mesh.rs`, and `src/atlas.rs` independent of the desktop. Use `--no-default-features` to check the headless build. Keep file IO and image decoding off the UI thread.
- Preserve inputs. Keep inspection local, with no telemetry, services, external-resource fetching or unattended writes. Bound input size and decoded allocations, and return actionable errors for malformed inputs. The crate forbids `unsafe`.
- Use public format documentation and original fixtures. Record compatibility sources and asset provenance. Use dependencies and assets with compatible licenses.
- Add focused tests for parser and behavior changes. Exercise visible changes on a real or virtual display and inspect a screenshot. Update the README and changelog in the same PR and report the platforms and workflows actually checked.
- Run the locked checks in [CONTRIBUTING.md](CONTRIBUTING.md) with the pinned toolchain. Release work follows the maintainer process documented there.
