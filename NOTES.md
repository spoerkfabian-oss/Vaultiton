# Notes

The project's memory: owner decisions, technical decisions, open issues, short phase log.

## Owner decisions
- 2026-12-23: Rust, `eframe`/`egui`, SQLite. Crates `vault-core`, `vault-preview`, `vault-app`. Windows 10/11 first, Linux too.
- 2026-12-23: Original files are never moved, renamed or changed. The UI never blocks.
- 2026-12-23: Documentation and code in English, answers to the owner in German.
- 2026-12-23: The program is called **Vaultiton**. Licence MIT OR Apache-2.0. The interface is in English.

## Facts about the suite (checked 2026-12-23)
- `.musiton` songs are **RON**, not JSON. A song lives in `<name>/<name>.musiton` with `audio/`, `autosave/` … beside it.
- Ambiton presets are JSON with `"format": "ambiton-preset"`, plus `category` and `variant` (no `name`).
- Soundify cannot save presets yet. Until it can, its files are recognised by a `format` that starts with `soundify`, or by a folder named Soundify.
- `.umat` and `.uminst` are JSON without a name field. An Ungine project folder contains a `*.ungineproj` file.

## Technical decisions
- 2026-12-23: Rust 1.97.0, the version the rest of the suite uses.
- 2026-12-23: `vault-preview` is created in phase 2 with its first real code, not as an empty crate now.

- 2026-12-23: `.mid`, `.glb`, `.gltf`, `.png` and sounds belong to the program whose folder they are in, otherwise to "Other". The type alone does not prove anything.
- 2026-12-23: Speed with 100,000 files on the owner's laptop: first scan 6 s, rescan 0.35 s, search at most 0.15 s. Measure again with `cargo test --release -p vault-core -- --ignored --nocapture`.
- 2026-12-24: Tags that differ only in case are the same tag, umlauts included. Changing a file that has left the index is an error, never a silent success.
- 2026-12-24: The program scans all folders at every start. The list ends at 10,000 files; the search narrows it down.
- 2026-12-24: `eframe` uses the fonts of the system, so names in any script are readable.
- 2026-12-24: Packaging (first half of phase 4) comes before phase 2, because the owner wants Vaultiton public and in the Creative Hub now. The hub updates Vaultiton; its own updater follows in phase 4.
- 2026-12-24: Contract with the Creative Hub (its `catalog.rs`): release tags `build-<n>`; the five file names in `release.yml`; program `vaultiton(.exe)`; folders `%LOCALAPPDATA%\Vaultiton` and `/opt/vaultiton`; Linux package `vaultiton` with version `0.1.0.<n>`; `build.txt` with the build number beside the program.
- 2026-12-24: The Windows setup is made by `cargo-packager` (NSIS), like Ambiton's and Musiton's, not by Inno Setup as the guide says: the hub knows how to run it without questions.
- 2026-12-24: Ambiton saves presets as `.ambiton` since its build 18 (JSON as before); older ones end in `.json`.

## Open issues
- A renamed or moved file counts as a new one; its tags stay with the old, hidden entry.
- Linked files and folders (symlinks) are not listed.
- JSON details of OneDrive files that are not downloaded stay empty until the file changes.

## Phase log
- **Phase 1 (2026-12-24):** index with folders, scanner, recognition, annotations and full-text search; window with folder list, search, filters, scan progress and Cancel; remote control with screenshots. All tests pass on Windows in CI; nobody has clicked through the window there yet.
- **Phase 4, first half (2026-12-24):** first public release `build-2` with all five files, installed once by CI on Windows, Ubuntu and Fedora. Vaultiton is in the catalogue of the Creative Hub.
