---
name: gortex-views-search-9-dirs
description: "Work in the views/search +9 dirs area — 260 symbols across 20 files (77% cohesion)"
---

# views/search +9 dirs

260 symbols | 20 files | 77% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/search.rs`
- `crates/fx-app/src/explorer/search_tests.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/search/slot.rs`
- `crates/fx-app/src/search/view.rs`
- `crates/fx-app/src/search/worker.rs`
- `crates/fx-app/src/settings/search.rs`
- `crates/fx-app/src/tab.rs`
- `crates/fx-cli/src/find.rs`
- `crates/fx-core/src/meta/macmeta/tests.rs`
- `crates/fx-core/src/search/mod.rs`
- `crates/fx-gui/src/clipboard/windows.rs`
- `crates/fx-gui/src/views/search/bar.rs`
- `crates/fx-gui/src/views/search/mod.rs`
- `crates/fx-gui/src/views/search/results.rs`
- `crates/fx-gui/src/views/search/root_notice.rs`
- `crates/fx-gui/src/views/search/status.rs`
- `crates/fx-gui/src/views/search/unreadable.rs`
- `crates/fx-remote/src/s3/mod.rs`
- `crates/fx-remote/src/s3/read.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/search.rs` | dont_show_again, move_search_selection, text, reveal_search_hit, clear_search, ... |
| `crates/fx-app/src/explorer/search_tests.rs` | explorer, search_hidden_entries_follow_show_hidden, search_streams_hits_and_reports_stats, unreadable_root_fails_the_search, search_selection_moves_and_clamps, ... |
| `crates/fx-app/src/explorer/servers.rs` | path, fs, list_remote_view |
| `crates/fx-app/src/search/slot.rs` | take_held, view_mut, hold, view, root, ... |
| `crates/fx-app/src/search/view.rs` | hits, SearchView, query, text, Stopped, ... |
| `crates/fx-app/src/search/worker.rs` | drain, apply |
| `crates/fx-app/src/settings/search.rs` | default, glob_scope, result_cap, SearchSettings, warn_root, ... |
| `crates/fx-app/src/tab.rs` | navigate_to, location, select_after_load, search_slot_mut, name |
| `crates/fx-cli/src/find.rs` | hits, folder, event, hits, on_unreadable, ... |
| `crates/fx-core/src/meta/macmeta/tests.rs` | the_startup_volume_is_named_by_its_link |
| `crates/fx-core/src/search/mod.rs` | path, kind, Hits, Hit, 0, ... |
| `crates/fx-gui/src/clipboard/windows.rs` | clear |
| `crates/fx-gui/src/views/search/bar.rs` | view, ui, path, ui, color, ... |
| `crates/fx-gui/src/views/search/mod.rs` | copy_path, sync, open_selected, explorer, explorer, ... |
| `crates/fx-gui/src/views/search/results.rs` | view, Interaction, rows, ui, select, ... |
| `crates/fx-gui/src/views/search/root_notice.rs` | explorer, show, ctx |
| `crates/fx-gui/src/views/search/status.rs` | search, running_text, search, counts, search, ... |
| `crates/fx-gui/src/views/search/unreadable.rs` | view, view, ui, ctx, window, ... |
| `crates/fx-remote/src/s3/mod.rs` | range, path, open_read |
| `crates/fx-remote/src/s3/read.rs` | path, range, session, open_read |

## Entry Points

- `crates/fx-gui/src/views/search/results.rs::search_results_frame_time`

## Connected Communities

- **src/explorer +13 dirs** (53 cross-edges)
- **src/explorer +30 dirs** (13 cross-edges)
- **src/views +10 dirs** (13 cross-edges)
- **src/views +4 dirs · new** (7 cross-edges)
- **src/devices +10 dirs** (7 cross-edges)
- **src/explorer +4 dirs** (6 cross-edges)
- **fx-app/src · Tab** (4 cross-edges)
- **fx-core/src +5 dirs** (4 cross-edges)
- **fx-app/src · notify** (3 cross-edges)
- **views/search · field** (3 cross-edges)
- **views/properties +1 dirs** (3 cross-edges)
- **src/settings · path** (2 cross-edges)
- **src/s3 +15 dirs** (2 cross-edges)
- **fx-gui/src · entry_cells** (2 cross-edges)
- **src/sys +16 dirs** (2 cross-edges)
- **src/search · view** (1 cross-edges)
- **src/search · exactly_cap_hits_do_not_overflo…** (1 cross-edges)
- **fx-core · as_str** (1 cross-edges)
- **views/properties +4 dirs** (1 cross-edges)
- **fx-app/src +6 dirs · find** (1 cross-edges)
- **src/sys +6 dirs** (1 cross-edges)
- **src/explorer · open_path** (1 cross-edges)
- **fx-cli/src · plural** (1 cross-edges)
- **src/sys +1 dirs** (1 cross-edges)
- **views/search · name_cell** (1 cross-edges)
- **src/properties +13 dirs** (1 cross-edges)
- **src/properties +6 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-33")
explore(operation:"context", task:"understand views/search +9 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-gui/src/views/search/results.rs::search_results_frame_time"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
