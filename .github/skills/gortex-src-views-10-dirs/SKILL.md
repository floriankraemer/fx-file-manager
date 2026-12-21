---
name: gortex-src-views-10-dirs
description: "Work in the src/views +10 dirs area — 608 symbols across 40 files (79% cohesion)"
---

# src/views +10 dirs

608 symbols | 40 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/previews.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/wsl.rs`
- `crates/fx-gui/src/clipboard/text.rs`
- `crates/fx-gui/src/command.rs`
- `crates/fx-gui/src/theme.rs`
- `crates/fx-gui/src/views/about.rs`
- `crates/fx-gui/src/views/banner.rs`
- `crates/fx-gui/src/views/bulk_rename/fields.rs`
- `crates/fx-gui/src/views/bulk_rename/widgets.rs`
- `crates/fx-gui/src/views/compress.rs`
- `crates/fx-gui/src/views/connect/gdrive.rs`
- `crates/fx-gui/src/views/connect/home.rs`
- `crates/fx-gui/src/views/connect/select.rs`
- `crates/fx-gui/src/views/dialogs.rs`
- `crates/fx-gui/src/views/dnd.rs`
- `crates/fx-gui/src/views/entries.rs`
- `crates/fx-gui/src/views/grid.rs`
- `crates/fx-gui/src/views/icons.rs`
- `crates/fx-gui/src/views/menu.rs`
- `crates/fx-gui/src/views/modal.rs`
- `crates/fx-gui/src/views/network_folder.rs`
- `crates/fx-gui/src/views/palette.rs`
- `crates/fx-gui/src/views/path_bar.rs`
- `crates/fx-gui/src/views/path_dropdown.rs`
- `crates/fx-gui/src/views/properties/rows.rs`
- `crates/fx-gui/src/views/search/bar.rs`
- `crates/fx-gui/src/views/server_look.rs`
- `crates/fx-gui/src/views/server_sidebar.rs`
- `crates/fx-gui/src/views/servers_list.rs`
- `crates/fx-gui/src/views/settings/mod.rs`
- `crates/fx-gui/src/views/status.rs`
- `crates/fx-gui/src/views/table.rs`
- `crates/fx-gui/src/views/thumbs.rs`
- `crates/fx-gui/src/views/toast.rs`
- `crates/fx-gui/src/views/toolbar.rs`
- `crates/fx-gui/src/views/toolbar_tests.rs`
- `crates/fx-gui/src/views/transfers.rs`
- `crates/fx-gui/src/views/xdnd.rs`
- `crates/fx-remote/src/gdrive/read.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/previews.rs` | discard_thumbnails |
| `crates/fx-app/src/explorer/servers.rs` | servers |
| `crates/fx-app/src/wsl.rs` | Key, drop, 0 |
| `crates/fx-gui/src/clipboard/text.rs` | field, text_fields_still_paste |
| `crates/fx-gui/src/command.rs` | key_name, key, key_from_name, name |
| `crates/fx-gui/src/theme.rs` | on_accent |
| `crates/fx-gui/src/views/about.rs` | version, escape_closes_the_window, ui, content, ctx, ... |
| `crates/fx-gui/src/views/banner.rs` | ui, ui, Banner, note, ui, ... |
| `crates/fx-gui/src/views/bulk_rename/fields.rs` | ui, number, rule |
| `crates/fx-gui/src/views/bulk_rename/widgets.rs` | text, dim |
| `crates/fx-gui/src/views/compress.rs` | paths, explorer, entered, an_existing_name_cannot_be_confirmed, state, ... |
| `crates/fx-gui/src/views/connect/gdrive.rs` | ui, waiting_row |
| `crates/fx-gui/src/views/connect/home.rs` | enter, take_keys, Keys, query_empty, ui, ... |
| `crates/fx-gui/src/views/connect/select.rs` | placeholder, paint_box, ui, lit, rect |
| `crates/fx-gui/src/views/dialogs.rs` | delete, path, file_name, permanent, ui, ... |
| `crates/fx-gui/src/views/dnd.rs` | viewport, ctx, feedback, modifier, ctx, ... |
| `crates/fx-gui/src/views/entries.rs` | the_menu_entry_asks_for_the_properties_when_clicked, scroll, R, below_content |
| `crates/fx-gui/src/views/grid.rs` | offset, rows, out, i, wanted, ... |
| `crates/fx-gui/src/views/icons.rs` | key, ui, paint_entry_sized, pt, px, ... |
| `crates/fx-gui/src/views/menu.rs` | heading, text, ui |
| `crates/fx-gui/src/views/modal.rs` | ui, ui, ui, fit_width, window, ... |
| `crates/fx-gui/src/views/network_folder.rs` | show, explorer, ui, ui, buttons, ... |
| `crates/fx-gui/src/views/palette.rs` | filter, show, enter, Keys, state, ... |
| `crates/fx-gui/src/views/path_bar.rs` | text_changed, highlight, ui, step, list_open, ... |
| `crates/fx-gui/src/views/path_dropdown.rs` | ctx, rows, caption, pointer_over, ui, ... |
| `crates/fx-gui/src/views/properties/rows.rs` | heading, text, ui |
| `crates/fx-gui/src/views/search/bar.rs` | label, bar_label, ui |
| `crates/fx-gui/src/views/server_look.rs` | name, color |
| `crates/fx-gui/src/views/server_sidebar.rs` | rect, x0, paint_chevron, chevron, ui |
| `crates/fx-gui/src/views/servers_list.rs` | header, fixture, ui, remove_selected, explorer, ... |
| `crates/fx-gui/src/views/settings/mod.rs` | dirty, ui, footer, out |
| `crates/fx-gui/src/views/status.rs` | explorer, actions, ui, show |
| `crates/fx-gui/src/views/table.rs` | created_column_shows_the_birth_time_and_sorts_by_header_click, drag, ColumnDrag, title, spans, ... |
| `crates/fx-gui/src/views/thumbs.rs` | upload, shared, evict, ctx, slots, ... |
| `crates/fx-gui/src/views/toast.rs` | toast, show, ctx |
| `crates/fx-gui/src/views/toolbar.rs` | items, ui, scrolled_crumbs, crumbs, items, ... |
| `crates/fx-gui/src/views/toolbar_tests.rs` | sized, Fixture, losing_focus_closes_the_field, shows, type_text, ... |
| `crates/fx-gui/src/views/transfers.rs` | fraction_ignores_a_partial_byte_total, files, e, fraction, explorer, ... |
| `crates/fx-gui/src/views/xdnd.rs` | property, request, serve, request, store |
| `crates/fx-remote/src/gdrive/read.rs` | fill, drop_skipped |

## Entry Points

- `crates/fx-gui/src/views/table.rs::created_column_shows_the_birth_time_and_sorts_by_header_click`

## Connected Communities

- **src/explorer +13 dirs** (31 cross-edges)
- **src/explorer +30 dirs** (12 cross-edges)
- **src/views +4 dirs · new** (11 cross-edges)
- **src/sftp +17 dirs** (9 cross-edges)
- **src/views · rect** (5 cross-edges)
- **icon-theme/src +1 dirs** (4 cross-edges)
- **src/views · width** (4 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **src/servers +10 dirs** (4 cross-edges)
- **fx-app/src · lock** (4 cross-edges)
- **src/properties +6 dirs** (3 cross-edges)
- **views/connect +5 dirs** (3 cross-edges)
- **src/views +1 dirs · ConflictAnswer** (3 cross-edges)
- **src/views · hovered** (3 cross-edges)
- **fx-gui/src · Theme** (2 cross-edges)
- **views/search +9 dirs** (2 cross-edges)
- **src/views +4 dirs · Action** (2 cross-edges)
- **fx-gui/src · entry_cells** (2 cross-edges)
- **src/properties +13 dirs** (2 cross-edges)
- **src/views · viewport_id** (2 cross-edges)
- **src/views · entry** (2 cross-edges)
- **src/devices +2 dirs** (1 cross-edges)
- **src/views · name_cell** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **fx-app/src +2 dirs · buttons** (1 cross-edges)
- **views/bulk_rename +2 dirs** (1 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **fx-gui/src · dispatch** (1 cross-edges)
- **fx-app/src +1 dirs · Place** (1 cross-edges)
- **fx-core · error_count** (1 cross-edges)
- **src/views · delete_look** (1 cross-edges)
- **fx-app/src +6 dirs · then** (1 cross-edges)
- **views/connect +2 dirs** (1 cross-edges)
- **src/views · format_eta** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **src/explorer +1 dirs · paint_cells** (1 cross-edges)
- **src/views +1 dirs · Glyph** (1 cross-edges)
- **src/explorer +1 dirs · show** (1 cross-edges)
- **fx-remote/src · block_on** (1 cross-edges)
- **fx-core/src +5 dirs** (1 cross-edges)
- **fx-gui/src · contrast** (1 cross-edges)
- **fx-app/src · Tab** (1 cross-edges)
- **src/archive +5 dirs** (1 cross-edges)
- **src/devices +3 dirs** (1 cross-edges)
- **icon-theme/src +5 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-358")
explore(operation:"context", task:"understand src/views +10 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-gui/src/views/table.rs::created_column_shows_the_birth_time_and_sorts_by_header_click"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
