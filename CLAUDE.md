# CLAUDE.md — Rules for this repo

You are building a fast, local preset and asset archive in Rust (Windows 10/11 first, also Linux). It is the central browser for the files of the owner's creative suite: Ambiton, Soundify, Musiton and Ungine. The owner does not program; you write all the code.
Read `ARCHITECTURE.md`, `ROADMAP.md` and `NOTES.md` before every session. The general guide behind these rules is `Projekt-Leitfaden.md`.

## Workflow
- Work phase by phase from `ROADMAP.md`. Never start phase N+1 while phase N's acceptance criteria are unmet.
- Small, logical commits (Conventional Commits: `feat:`, `fix:`, `refactor:`, `test:`, `docs:`).
- Before every commit `scripts/check.sh` must end with `ALLGREEN`: `cargo fmt`, `cargo clippy` with warnings as errors, all tests.
- Work on a branch. `main` only after the owner's explicit OK. Never force-push.
- Look at a screenshot of every visible change before committing it (see "Remote control" in `ARCHITECTURE.md`).
- At the end of each phase: tick the boxes in `ROADMAP.md`, add a short entry to `NOTES.md` (what was built, decisions, known issues), push if a remote exists.
- Only ask the owner when a decision is irreversible (file format, licence, public API), costs money, is about taste or scope, or something is truly blocking. Otherwise decide and record it in `NOTES.md`.
- Agents: `planner` plans non-trivial tasks; always one `code-reviewer` after every change; all three reviewers (`team-review` skill) only when the owner asks; `coder-a` + `coder-b` (`pair-coding` skill) only for very big and difficult tasks.
- Explain user-visible results in plain language (what to click to test it).

## Hard rules
1. **The UI never blocks.** No file access, database access, hashing, decoding, thumbnail creation or waiting on the UI thread. That work runs on worker threads and reports back through channels, which the UI only polls with `try_recv`.
2. **The user's files are read-only.** Never move, rename, change or delete a file in a watched folder, and never create one there. Only the app's own data and cache folders are written.
3. **Annotations are never lost silently.** Tags, favourites and notes survive rescans, unplugged drives and files that are missing for a while. Only an action the user confirmed removes them.
4. **The UI never changes data directly.** It returns `Action` values; one place executes them.

## Code conventions
- Rust version pinned in `rust-toolchain.toml`.
- Crate boundaries as in `ARCHITECTURE.md`; `vault-core` never depends on a UI crate or on another `vault-*` crate.
- Errors: `thiserror` in libraries, `anyhow` only in the app. Messages tell the user what to do. No crashes on bad input: no `unwrap`/`expect` on anything that comes from files, the database or the user.
- Public items get doc comments. No dead code, no commented-out code. No `unsafe`.
- IDs are typed (newtypes), never raw integers across boundaries.
- Keys stored in the database are only added, never renamed. Schema changes are new migrations; released ones are never edited.
- Tests need no `sleep`, no network and no clock, and use temporary folders only.

## Documentation
- Keep README / ARCHITECTURE / ROADMAP / NOTES current in the same commit as the code. Every non-code folder has a short `README.md`.
- Code, comments and documentation in English. Answers to the owner in German, in plain click-by-click language.
