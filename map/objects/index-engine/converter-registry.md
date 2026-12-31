---
type: object
cluster: index-engine
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/converter/mod.rs
description: Converter registry, pure-Rust image conversion, leftover sample images
---

# Converter Registry

The `con:` image conversion table and executor (`src-tauri/src/converter/{mod,registry,image_conv}.rs`), using the pure-Rust `image` crate with default features disabled.

## Why this shape

- Registry table (`CONVERTERS`) keeps adding future formats (e.g., ffmpeg sidecar) to one entry instead of growing `if/else` chains.
- Source must be an exact full path picked from suggestions, and target must be a bare file name without `\`, `/`, or `:`, preventing wrong-folder collisions and path traversal.
- Overwriting existing destinations is strictly refused, and partial outputs on failure are deleted.

## Shape

- Supported formats (`registry.rs:43`, `64`): `png`, `jpg`, `jpeg`, `jfif`, `webp`, `bmp`, `tiff`, `tif` (canonical equality blocks e.g. `jfif` → `jpg`, `tif` → `tiff`).
- `convert_file(source_path, target_name)` (`converter/mod.rs:33`): validates source exists, bare target name, non-empty matching extensions, non-overwrite, calls `(converter.convert)(&src, &dest_path)`, cleans up partial file on `Err`.
- `image_conv::convert_image` (`image_conv.rs:19`): flattens transparency onto white for JPEG (`flatten_on_white`, `image_conv.rs:7`); preserves alpha for WebP/BMP when present.
- **Minor duplication:** `supported_source_extensions()` (`registry.rs:64`) repeats the extension list instead of deriving it from `CONVERTERS`.
- **Leftover assets:** `src-tauri/images/` holds 7 sample images; only `Lemon.jfif` is used (by unit test `test_successful_conversion_and_multi_folder` at `converter/mod.rs:221`).

Citations: `src-tauri/src/converter/mod.rs:33`, `src-tauri/src/converter/mod.rs:221`, `src-tauri/src/converter/registry.rs:43`, `src-tauri/src/converter/registry.rs:64`, `src-tauri/src/converter/registry.rs:69`, `src-tauri/src/converter/image_conv.rs:7`, `src-tauri/src/converter/image_conv.rs:19`

## Connected to

- **owns:** conversion rules and supported extension matrix
- **owned-by:** `way_finder` crate (`converter` module)
- **joins:** [IPC Commands](../runtime/ipc-commands.md) (`search_convertible`, `conversion_targets`, `convert_file`), [Launcher Window](../ui/launcher-window.md) (`#con` picker)
- **looks-like-but-is-not:** `config.crawler.include_extensions` / `exclude_extensions` (controls indexing scope, not convertible formats)

## If you change this

- **Hits:** `search_convertible` filter list, `conversion_targets` UI feedback, `convert_file` canonical-format checks, unit tests in `converter/mod.rs`.
- **Does not hit:** [Database](database.md) schema or `config.json`.

## Surfaces

| Surface | Role |
|---|---|
| [IPC Commands](../runtime/ipc-commands.md) | `search_convertible`, `conversion_targets`, `convert_file` (async, no DB lock) |
| Unit tests | Reads `src-tauri/images/Lemon.jfif` |

## See

- Source: [converter/mod.rs](../../../src-tauri/src/converter/mod.rs)
- Table: [registry.rs](../../../src-tauri/src/converter/registry.rs)
- Encoder: [image_conv.rs](../../../src-tauri/src/converter/image_conv.rs)
