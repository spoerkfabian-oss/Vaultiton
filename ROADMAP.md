# Roadmap

| Phase | Content | Status |
|---|---|---|
| 1 | Foundation, scanner, database | done |
| 2 | Fast preview and tags | planned |
| 3 | Integration into the suite | planned |
| 4 | Packaging and self-update | packaging built early, self-update planned |

A phase is done when every box is ticked, `scripts/check.sh` is green and `NOTES.md` has its entry.

## Phase 1 – Foundation, scanner, database
- [x] Repository, pinned toolchain, rules, docs, agents, CI
- [x] Add and remove any number of folders; the list survives a restart
- [x] Background scan with progress and Cancel; the window stays responsive
- [x] App (Ambiton, Soundify, Musiton, Ungine, Other) and file type are recognised automatically
- [x] SQLite index with migrations; tags, favourites and notes stored (UI for them in phase 2)
- [x] Full-text search over name, folder, tags, notes and JSON metadata, with filters for app, type, favourite and tag
- [x] List, search field, buttons All / Ambiton / Soundify / Musiton / Ungine, type filter
- [x] Remote control: run without a screen, click, type, take screenshots
- [x] Unit tests on temporary folders, including a proof that scanned files are never changed

## Phase 2 – Fast preview and tags
- [ ] Space plays the selected sound; volume; small waveform (cached)
- [ ] Thumbnail grid for images and textures (cached), large view in the detail panel
- [ ] Preset preview: name, type, number of parameters, readable raw content; also for RON (`.musiton`)
- [ ] Audio duration and sample rate, image resolution in the index
- [ ] Give tags, favourites and notes by click, filter by them, tag several selected files at once

## Phase 3 – Integration into the suite
- [ ] Drag files out of the archive into other programs
- [ ] Context menu: show in folder, copy path, open with the default program
- [ ] Live watching (`notify`): new exports appear by themselves

## Phase 4 – Packaging and self-update
- [x] Workflow "Release": Windows setup and portable, Linux `.deb`, `.rpm`, `.tar.gz` (`/opt/<name>`, desktop file, AppStream `metainfo.xml`)
- [x] Running build number `build-<n>`; only the five newest releases are kept
- [ ] Self-update with SHA-256 check, private work folder (mode 700) and `pkexec` on Linux
