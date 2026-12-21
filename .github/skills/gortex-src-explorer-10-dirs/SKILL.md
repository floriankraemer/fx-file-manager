---
name: gortex-src-explorer-10-dirs
description: "Work in the src/explorer +10 dirs area — 189 symbols across 23 files (68% cohesion)"
---

# src/explorer +10 dirs

189 symbols | 23 files | 68% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/connect.rs`
- `crates/fx-app/src/explorer/remote_ops.rs`
- `crates/fx-app/src/explorer/remote_tests.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/explorer/transfers.rs`
- `crates/fx-app/src/properties/model.rs`
- `crates/fx-app/src/properties/tabs.rs`
- `crates/fx-app/src/servers/banner_tests.rs`
- `crates/fx-app/src/servers/delete.rs`
- `crates/fx-app/src/servers/fixtures.rs`
- `crates/fx-app/src/servers/path_bar.rs`
- `crates/fx-app/src/tab.rs`
- `crates/fx-app/src/transfers.rs`
- `crates/fx-cli/src/remote.rs`
- `crates/fx-core/src/copy/remote/route/tests.rs`
- `crates/fx-core/src/fs/local.rs`
- `crates/fx-core/src/fs/mod.rs`
- `crates/fx-core/src/portable/fs.rs`
- `crates/fx-gui/src/views/banner.rs`
- `crates/fx-gui/src/views/disconnect.rs`
- `crates/fx-remote/src/ftp/mod.rs`
- `crates/fx-remote/src/webdav/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/connect.rs` | finish_drive_sign_in, email, draft, server |
| `crates/fx-app/src/explorer/remote_ops.rs` | dest, paths, crosses_servers, sources, must_delete_permanently |
| `crates/fx-app/src/explorer/remote_tests.rs` | wait_until, dialer, what, deleting_on_a_server_without_trash_is_permanent_and_asks_first, a_restored_server_tab_stays_disconnected, ... |
| `crates/fx-app/src/explorer/server_actions.rs` | tab, tab_color, served, is_saved_server, machine_chip, ... |
| `crates/fx-app/src/explorer/servers.rs` | id, id, id, tab_title, connection_state, ... |
| `crates/fx-app/src/explorer/transfers.rs` | dst, can_replace_at |
| `crates/fx-app/src/properties/model.rs` | kind, items, Tab |
| `crates/fx-app/src/properties/tabs.rs` | content, build |
| `crates/fx-app/src/servers/banner_tests.rs` | deleting_without_a_trash_is_permanent_and_warns, deleting_with_a_trash_is_recoverable |
| `crates/fx-app/src/servers/delete.rs` | warning, server, permanent, RemoteDeletePrompt, title, ... |
| `crates/fx-app/src/servers/fixtures.rs` | error, dial_count, fail_listing |
| `crates/fx-app/src/servers/path_bar.rs` | MachineChip, server, kind, saved, name, ... |
| `crates/fx-app/src/tab.rs` | title, state, location |
| `crates/fx-app/src/transfers.rs` | cancel, id |
| `crates/fx-cli/src/remote.rs` | caps |
| `crates/fx-core/src/copy/remote/route/tests.rs` | move_stays_on_the_server_with_rename_or_server_move, rename, different_servers_always_stream, copy, server_move, ... |
| `crates/fx-core/src/fs/local.rs` | caps |
| `crates/fx-core/src/fs/mod.rs` | LOCAL, ranged_read, writable, server_move, server_copy, ... |
| `crates/fx-core/src/portable/fs.rs` | caps |
| `crates/fx-gui/src/views/banner.rs` | ui, explorer, connection_lost |
| `crates/fx-gui/src/views/disconnect.rs` | id, explorer, buttons, show, ctx, ... |
| `crates/fx-remote/src/ftp/mod.rs` | caps |
| `crates/fx-remote/src/webdav/mod.rs` | caps |

## Connected Communities

- **src/explorer +13 dirs** (58 cross-edges)
- **src/servers +10 dirs** (26 cross-edges)
- **src/properties +13 dirs** (12 cross-edges)
- **src/sftp +17 dirs** (8 cross-edges)
- **src/views +10 dirs** (8 cross-edges)
- **src/explorer +30 dirs** (6 cross-edges)
- **src/servers +2 dirs · ServerConfig** (3 cross-edges)
- **src/explorer +3 dirs · new** (3 cross-edges)
- **src/servers · disconnect_impact** (2 cross-edges)
- **fx-app/src +6 dirs · then** (2 cross-edges)
- **fx-app/src · run_server_action** (2 cross-edges)
- **fx-app/src · pause** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **src/views +1 dirs · ConflictAnswer** (1 cross-edges)
- **src/servers +5 dirs** (1 cross-edges)
- **src/servers +3 dirs · Snapshot** (1 cross-edges)
- **fx-app/src +6 dirs · find** (1 cross-edges)
- **src/explorer +1 dirs · show** (1 cross-edges)
- **fx-app/src +5 dirs** (1 cross-edges)
- **fx-remote/src +1 dirs** (1 cross-edges)
- **src/fs · to_local** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-29")
explore(operation:"context", task:"understand src/explorer +10 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
