# Architecture

Describes the code as it is. Parts marked **(planned)** do not exist yet.

## Crates

```
vault-app ──► vault-preview (planned) ──► vault-core
    └────────────────────────────────────────▲
```

| Crate | Job | Must not |
|---|---|---|
| `vault-core` | data model, scanner, SQLite index, search and filter logic | know the UI or any other `vault-*` crate |
| `vault-preview` **(planned, phase 2)** | audio info, waveforms, thumbnails, readable summaries of presets | open a window |
| `vault-app` | desktop window (`eframe`/`egui`), worker threads, remote control | access files or the database on the UI thread |

## Rules

| Rule | Statement |
|---|---|
| **R-1** | The UI thread never waits: no file, database or dialog call. |
| **R-2** | Watched folders are only read. |
| **R-3** | Tags, favourites and notes only disappear through an action the user confirmed. |
| **R-4** | Text keys (`App`, `Kind`) and released migrations never change; new ones are appended. |
| **R-5** | `assets.search_text` is rebuilt in the same transaction as any change to its sources (`rebuild_search_text`). |

## vault-core

| File | Content |
|---|---|
| `model.rs` | typed ids, `App`, `Kind`, `Folder` |
| `schema.rs` | tables, migrations (`user_version`), the condition for "annotated" |
| `library.rs` | `Library`: one connection; add, list and remove folders |
| `detect.rs` | what a file is and whose it is |
| `scan.rs` | compares a folder with the index |
| `annotate.rs` | favourites, notes, tags |
| `search.rs` | `Query` to SQL, results |

**Paths.** `folders.root` is absolute, `assets.rel_path` is relative with `/`. A file is identified by both, so a moved drive needs one changed row. A folder inside a watched folder cannot be added; a folder around watched ones absorbs them, including all annotations. Both only hold for folders the scan really enters (`library::reaches` and the scanner share `is_skipped_folder`). On Windows, spellings that differ in case are the same file.

**Recognition**, first match wins:
1. File types only one program writes: `.musiton`; `.umat`, `.uminst`, `.uprefab`, `.ucue`.
2. The `format` field of a JSON file (`ambiton-…`, `soundify-…`).
3. The place, from the file's folder upwards: a `*.ungineproj` file, a song folder (`X/X.musiton`), or a program's name as a word in the folder name.
4. Otherwise `Other`.

When these rules change, `detect::VERSION` is raised; the next scan then reads unchanged files again.

**Scan.** Size and time decide whether a file is read. The place is checked every time. Files are written in batches of 500, so other writers wait only briefly. Skipped: folders starting with a dot, `node_modules`, folders with a `CACHEDIR.TAG`, and `autosave` / `peaks` in a song folder. Links are not followed. Files that cannot be read now keep their entry and are tried again. Gone files are deleted from the index, or only hidden (`missing`) if annotated. Nothing is forgotten if the scan was cancelled, the folder is unreachable or suddenly empty, or a subfolder cannot be read.

**Search.** All searchable text of a file is one lowercase column, indexed by FTS5 with trigrams, so parts of words are found. Words of one or two characters are too short for that index and use a table scan.
