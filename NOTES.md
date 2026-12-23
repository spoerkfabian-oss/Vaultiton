# Notes

The project's memory: owner decisions, technical decisions, open issues, short phase log.

## Owner decisions
- 2026-12-23: Rust, `eframe`/`egui`, SQLite. Crates `vault-core`, `vault-preview`, `vault-app`. Windows 10/11 first, Linux too.
- 2026-12-23: Original files are never moved, renamed or changed. The UI never blocks.
- 2026-12-23: Documentation and code in English, answers to the owner in German.

## Facts about the suite (checked 2026-12-23)
- `.musiton` songs are **RON**, not JSON. A song lives in `<name>/<name>.musiton` with `audio/`, `autosave/` … beside it.
- Ambiton presets are JSON with `"format": "ambiton-preset"`, plus `category` and `variant` (no `name`).
- Soundify cannot save presets yet. Until it can, its files are recognised by a `format` that starts with `soundify`, or by a folder named Soundify.
- `.umat` and `.uminst` are JSON without a name field. An Ungine project folder contains a `*.ungineproj` file.

## Technical decisions
- 2026-12-23: Rust 1.97.0, the version the rest of the suite uses.
- 2026-12-23: `vault-preview` is created in phase 2 with its first real code, not as an empty crate now.

## Open issues
None yet.

## Phase log
None yet.
