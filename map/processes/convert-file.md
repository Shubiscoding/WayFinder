---
type: process
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
description: con: image suggestion picker, target validation, and pure-Rust in-place conversion
consumes: ["../objects/ui/launcher-window.md", "../objects/index-engine/converter-registry.md", "../objects/index-engine/database.md"]
produces: ["../objects/index-engine/converter-registry.md"]
---

# convert-file

Picks an exact indexed image path in `con:` mode and writes a converted sibling file next to the original without overwriting.

## Input → Movement → Output

The user searches for a convertible image in `con:` mode via `search_convertible`, picks a suggestion (remembering its exact full path), and enters a target name or extension in the second field. Rust runs `convert_file(source_path, target_name)` asynchronously off the UI thread with no DB lock, validates bare target name, format pair, and non-overwrite, and invokes `image_conv::convert_image`. On success a new sibling file is saved next to the original and the footer displays `Saved <target> in <folder>`; on failure any partial output is deleted and `showError` displays the message.

## Why this shape

Remembering the picked full path eliminates bare-name collisions when multiple folders hold files with the same name. Refusing overwrites and rejecting `\`, `/`, and `:` guarantee conversions stay safely in the source's directory and never destroy existing files.

## Steps

1. Typing in `con:` (no file picked) invokes `search_convertible` filtered by `registry::supported_source_extensions()` (`src-tauri/src/main.rs:405`, `src-tauri/src/search_engine/search.rs:47`, `src-tauri/src/converter/registry.rs:64`).
2. Picking a hit calls `pickFile(h)`, queries `conversion_targets(ext)`, displays `to` + `input2`, and prefills `<stem>.` (`frontend/script.js:538`, `src-tauri/src/main.rs:419`, `src-tauri/src/converter/registry.rs:69`).
3. Confirming calls `executeConversion(sourcePath, targetName)` → async `convert_file` (`frontend/script.js:563`, `src-tauri/src/main.rs:430`).
4. `converter::convert_file` validates source file, bare target name, non-empty extensions, canonical non-identity (`jfif`/`jpeg`/`jpg`, `tif`/`tiff`), registry lookup, and non-existence of `dest_path` (`src-tauri/src/converter/mod.rs:33`).
5. `image_conv::convert_image` decodes, flattens alpha to white for JPEG (`flatten_on_white`), encodes with `save_with_format`, and cleans up partial file on error (`src-tauri/src/converter/image_conv.rs:7`, `19`).
6. The live watcher (if running) later picks up the newly written file in `index.db`.

## If you change this

- **Hits:** [Converter Registry](../objects/index-engine/converter-registry.md), [Launcher Window](../objects/ui/launcher-window.md) (`pickFile` / `searchConvert` canonical format check).
- **Does not hit:** [Database](../objects/index-engine/database.md) schema or [Config](../objects/runtime/config.md).

## Surfaces

| Surface | Role |
|---|---|
| [Launcher Window](../objects/ui/launcher-window.md) | Two-field `con:` picker UI and status/error display |
| Disk | Reads source file; creates new sibling file without touching source |

## See

- Objects: [Converter Registry](../objects/index-engine/converter-registry.md), [Launcher Window](../objects/ui/launcher-window.md), [IPC Commands](../objects/runtime/ipc-commands.md)
- Source: [converter/mod.rs](../../src-tauri/src/converter/mod.rs), [image_conv.rs](../../src-tauri/src/converter/image_conv.rs)
