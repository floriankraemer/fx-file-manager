---
name: gortex-src-views-4-dirs-action
description: "Work in the src/views +4 dirs · Action area — 330 symbols across 13 files (76% cohesion)"
---

# src/views +4 dirs · Action

330 symbols | 13 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/archive.rs`
- `crates/fx-gui/src/action.rs`
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/views/commandbar.rs`
- `crates/fx-gui/src/views/compress.rs`
- `crates/fx-gui/src/views/connect/gdrive.rs`
- `crates/fx-gui/src/views/dnd.rs`
- `crates/fx-gui/src/views/entries.rs`
- `crates/fx-gui/src/views/menu.rs`
- `crates/fx-gui/src/views/menubar.rs`
- `crates/fx-gui/src/views/server_menu.rs`
- `crates/fx-gui/src/views/sidebar.rs`
- `crates/fx-gui/src/views/tabs/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/archive.rs` | quick_zip_name_of, path, compress_path_to_zip, path, archive_folder_of, ... |
| `crates/fx-gui/src/action.rs` | 0, 0, SetIconSize, CompressZip, Delete, ... |
| `crates/fx-gui/src/app.rs` | action, dispatch_explorer, ctx, ex |
| `crates/fx-gui/src/views/commandbar.rs` | label, enabled, show, actions, command, ... |
| `crates/fx-gui/src/views/compress.rs` | path, for_path |
| `crates/fx-gui/src/views/connect/gdrive.rs` | editing, SignIn, ui, view, draft, ... |
| `crates/fx-gui/src/views/dnd.rs` | cursor, pixels_per_point |
| `crates/fx-gui/src/views/entries.rs` | RowMenu, zip_name, ui, connect_item, menu, ... |
| `crates/fx-gui/src/views/menu.rs` | enabled, ui, draw, enabled, selected, ... |
| `crates/fx-gui/src/views/menubar.rs` | ui, view_menu, actions, ui, explorer, ... |
| `crates/fx-gui/src/views/server_menu.rs` | actions, ui, explorer, show, id |
| `crates/fx-gui/src/views/sidebar.rs` | bookmark_items, actions, target, ui, ui, ... |
| `crates/fx-gui/src/views/tabs/mod.rs` | actions, explorer, show, ui |

## Connected Communities

- **src/explorer +13 dirs** (55 cross-edges)
- **src/views +10 dirs** (16 cross-edges)
- **fx-app/src · notify** (4 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **fx-app/src +6 dirs · then** (3 cross-edges)
- **src/explorer +30 dirs** (3 cross-edges)
- **src/settings +2 dirs** (2 cross-edges)
- **src/views +4 dirs · new** (2 cross-edges)
- **fx-app/src · Tab** (2 cross-edges)
- **src/properties +13 dirs** (2 cross-edges)
- **src/devices +3 dirs** (2 cross-edges)
- **src/views · hovered** (2 cross-edges)
- **src/views · Intent** (1 cross-edges)
- **src/devices · only_removable_and_optical_devi…** (1 cross-edges)
- **src/views · x11_session** (1 cross-edges)
- **views/connect +2 dirs** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **src/servers · only_remove_is_destructive_and_…** (1 cross-edges)
- **src/explorer +2 dirs · tree** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **views/connect · text_row** (1 cross-edges)
- **fx-app/src +6 dirs · find** (1 cross-edges)
- **src/views +2 dirs** (1 cross-edges)
- **views/connect +5 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-304")
explore(operation:"context", task:"understand src/views +4 dirs · Action", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
