# Schema — WayFinder System Map

Closed set of note types, required frontmatter, and naming rules for `map/`.

## Node types

| `type:` | Lives at | Template |
|---|---|---|
| `object` | `objects/<cluster>/<slug>.md` | `_templates/object.md` |
| `process` | `processes/<slug>.md` *(created in Slice 3)* | `_templates/process.md` |

## Frontmatter fields

| Field | Values | Required on |
|---|---|---|
| `type` | `object` \| `process` | all |
| `cluster` | `runtime` \| `index-engine` \| `ui` | `object` |
| `universe` | `live` \| `leftover` \| `ghost` | `object` |
| `status` | `stub` \| `verified` \| `stale` | all |
| `entity` | path from `WayFinder/` root (e.g. `src-tauri/src/config.rs`) | `object` |
| `description` | short one-line summary for `_index.md` | optional |
| `consumes` / `produces` | list of relative `.md` paths to object cards | `process` |

`status: verified` is allowed **only** with a date, branch/commit (note staged changes if applicable), and `path:line` citations.

## Naming

- All card slugs are `kebab-case.md`.
- Generated indexes are always `_index.md` (built by `_tools/index.py`).
- Standard markdown relative links only (not Obsidian wikilinks).
