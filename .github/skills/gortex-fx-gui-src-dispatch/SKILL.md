---
name: gortex-fx-gui-src-dispatch
description: "Work in the fx-gui/src · dispatch area — 242 symbols across 6 files (78% cohesion)"
---

# fx-gui/src · dispatch

242 symbols | 6 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/views/dialogs.rs`
- `crates/fx-gui/src/views/dnd.rs`
- `crates/fx-gui/src/views/network_folder.rs`
- `crates/fx-gui/src/views/servers_list.rs`
- `crates/fx-gui/src/views/settings/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-gui/src/app.rs` | open_requested_server_list, internal_drop_area, title, ui, quitting, ... |
| `crates/fx-gui/src/views/dialogs.rs` | BulkRename, Dialog, conflict, rename_path, paths, ... |
| `crates/fx-gui/src/views/dnd.rs` | viewport, ctx, released, ctx, viewport, ... |
| `crates/fx-gui/src/views/network_folder.rs` | letters, address, with_address, State, other_credentials, ... |
| `crates/fx-gui/src/views/servers_list.rs` | new, form, State, selected |
| `crates/fx-gui/src/views/settings/mod.rs` | take_manage_servers |

## Connected Communities

- **src/explorer +13 dirs** (30 cross-edges)
- **src/explorer +30 dirs** (7 cross-edges)
- **src/views +10 dirs** (7 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **src/explorer +2 dirs · DropArea** (4 cross-edges)
- **fx-gui/src · Theme** (3 cross-edges)
- **views/search +9 dirs** (3 cross-edges)
- **src/devices +10 dirs** (3 cross-edges)
- **src/views +4 dirs · Action** (2 cross-edges)
- **views/connect +5 dirs** (2 cross-edges)
- **views/properties +1 dirs** (2 cross-edges)
- **fx-app/src · rep** (2 cross-edges)
- **src/explorer +4 dirs** (1 cross-edges)
- **fx-app/src · Tab** (1 cross-edges)
- **views/settings · Category** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)
- **src/views · harness** (1 cross-edges)
- **src/views · rect** (1 cross-edges)
- **src/views · recording** (1 cross-edges)
- **src/views · free_of_windows** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **src/sftp +17 dirs** (1 cross-edges)
- **fx-gui/src +2 dirs** (1 cross-edges)
- **src/views · viewport_id** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-256")
explore(operation:"context", task:"understand fx-gui/src · dispatch", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
