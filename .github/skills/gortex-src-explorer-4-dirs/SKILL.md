---
name: gortex-src-explorer-4-dirs
description: "Work in the src/explorer +4 dirs area — 215 symbols across 13 files (77% cohesion)"
---

# src/explorer +4 dirs

215 symbols | 13 files | 77% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/loading.rs`
- `crates/fx-app/src/explorer/restore.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/explorer/session.rs`
- `crates/fx-app/src/explorer/tab_groups.rs`
- `crates/fx-app/src/explorer/tab_groups_tests.rs`
- `crates/fx-app/src/explorer/tabs.rs`
- `crates/fx-app/src/explorer/windows.rs`
- `crates/fx-app/src/tab.rs`
- `crates/fx-core/src/sys/windows.rs`
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/views/tabs/editor.rs`
- `crates/fx-gui/src/views/tabs/tests.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/loading.rs` | apply_completed, active_loaded, Applied, done, changed, ... |
| `crates/fx-app/src/explorer/restore.rs` | resolve_missing_in, replacement, w, missing |
| `crates/fx-app/src/explorer/server_actions.rs` | tab_id, close_or_leave |
| `crates/fx-app/src/explorer/session.rs` | saved, restore_windows, save_session |
| `crates/fx-app/src/explorer/tab_groups.rs` | group, group, w, remove_from_group, group, ... |
| `crates/fx-app/src/explorer/tab_groups_tests.rs` | move_tab_to_another_window_ignores_a_foreign_group, folder, explorer, group_tabs_across_windows_closes_an_emptied_source, move_group_closes_an_emptied_source_window, ... |
| `crates/fx-app/src/explorer/tabs.rs` | index, step, from, set_active, move_tab, ... |
| `crates/fx-app/src/explorer/windows.rs` | new, group, next_tick, has_group, Window, ... |
| `crates/fx-app/src/tab.rs` | expect_visit, group, set_group |
| `crates/fx-core/src/sys/windows.rs` | network_share, drive |
| `crates/fx-gui/src/app.rs` | ctx, item, window, explorer, on_exit, ... |
| `crates/fx-gui/src/views/tabs/editor.rs` | explorer, apply, group, choice, actions |
| `crates/fx-gui/src/views/tabs/tests.rs` | a_collapsed_group_still_shows_the_active_tab, collapsing_a_group_keeps_the_active_tab_in_view |

## Entry Points

- `crates/fx-app/src/explorer/tab_groups_tests.rs::a_path_that_is_not_utf8_never_stops_the_state_from_being_saved`

## Connected Communities

- **src/explorer +13 dirs** (67 cross-edges)
- **src/devices +10 dirs** (21 cross-edges)
- **src/explorer +30 dirs** (14 cross-edges)
- **fx-app/src +6 dirs · find** (7 cross-edges)
- **src/properties +13 dirs** (6 cross-edges)
- **src/views · harness** (4 cross-edges)
- **fx-app/src · Tab** (2 cross-edges)
- **views/properties +4 dirs** (2 cross-edges)
- **fx-app/src · load_remote_tab** (2 cross-edges)
- **src/sftp +17 dirs** (1 cross-edges)
- **src/s3 +15 dirs** (1 cross-edges)
- **src/meta +5 dirs** (1 cross-edges)
- **fx-app/src +6 dirs · then** (1 cross-edges)
- **src/explorer +5 dirs** (1 cross-edges)
- **src/servers +5 dirs** (1 cross-edges)
- **views/search +9 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-35")
explore(operation:"context", task:"understand src/explorer +4 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-app/src/explorer/tab_groups_tests.rs::a_path_that_is_not_utf8_never_stops_the_state_from_being_saved"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
