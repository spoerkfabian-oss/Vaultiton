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
