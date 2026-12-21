---
name: gortex-src-explorer-13-dirs
description: "Work in the src/explorer +13 dirs area — 947 symbols across 74 files (75% cohesion)"
---

# src/explorer +13 dirs

947 symbols | 74 files | 75% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/session.rs`
- `crates/fx-app/src/columns.rs`
- `crates/fx-app/src/explorer/archive.rs`
- `crates/fx-app/src/explorer/archive_tests.rs`
- `crates/fx-app/src/explorer/bookmarks.rs`
- `crates/fx-app/src/explorer/bulk_rename_tests.rs`
- `crates/fx-app/src/explorer/cloud.rs`
- `crates/fx-app/src/explorer/entries.rs`
- `crates/fx-app/src/explorer/file_ops.rs`
- `crates/fx-app/src/explorer/loading.rs`
- `crates/fx-app/src/explorer/mod.rs`
- `crates/fx-app/src/explorer/notices.rs`
- `crates/fx-app/src/explorer/places.rs`
- `crates/fx-app/src/explorer/preload.rs`
- `crates/fx-app/src/explorer/previews.rs`
- `crates/fx-app/src/explorer/properties.rs`
- `crates/fx-app/src/explorer/remote_tests.rs`
- `crates/fx-app/src/explorer/restore.rs`
- `crates/fx-app/src/explorer/revalidate.rs`
- `crates/fx-app/src/explorer/search.rs`
- `crates/fx-app/src/explorer/search_tests.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/explorer/session.rs`
- `crates/fx-app/src/explorer/settings.rs`
- `crates/fx-app/src/explorer/suggestions.rs`
- `crates/fx-app/src/explorer/suggestions_tests.rs`
- `crates/fx-app/src/explorer/tab_groups_tests.rs`
- `crates/fx-app/src/explorer/tabs.rs`
- `crates/fx-app/src/explorer/tests.rs`
- `crates/fx-app/src/explorer/transfers.rs`
- `crates/fx-app/src/explorer/tree.rs`
- `crates/fx-app/src/explorer/watch.rs`
- `crates/fx-app/src/explorer/windows.rs`
- `crates/fx-app/src/format.rs`
- `crates/fx-app/src/ops.rs`
- `crates/fx-app/src/path_input.rs`
- `crates/fx-app/src/settings/archive.rs`
- `crates/fx-app/src/settings/columns.rs`
- `crates/fx-app/src/settings/mod.rs`
- `crates/fx-app/src/settings/paths.rs`
- `crates/fx-app/src/state.rs`
- `crates/fx-app/src/tab.rs`
- `crates/fx-app/src/view.rs`
- `crates/fx-core/src/location.rs`
- `crates/fx-core/src/location/tests.rs`
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/command.rs`
- `crates/fx-gui/src/main.rs`
- `crates/fx-gui/src/test_support.rs`
- `crates/fx-gui/src/views/bulk_rename/mod.rs`
- `crates/fx-gui/src/views/compress.rs`
- `crates/fx-gui/src/views/dialogs.rs`
- `crates/fx-gui/src/views/entries.rs`
- `crates/fx-gui/src/views/grid.rs`
- `crates/fx-gui/src/views/native_drag.rs`
- `crates/fx-gui/src/views/path_bar.rs`
- `crates/fx-gui/src/views/properties/mod.rs`
- `crates/fx-gui/src/views/properties/tests.rs`
- `crates/fx-gui/src/views/search/mod.rs`
- `crates/fx-gui/src/views/search/results.rs`
- `crates/fx-gui/src/views/server_sidebar.rs`
- `crates/fx-gui/src/views/settings/mod.rs`
- `crates/fx-gui/src/views/settings/rows.rs`
- `crates/fx-gui/src/views/sidebar.rs`
- `crates/fx-gui/src/views/table.rs`
- `crates/fx-gui/src/views/tabs/editor.rs`
- `crates/fx-gui/src/views/tabs/intent.rs`
- `crates/fx-gui/src/views/tabs/mod.rs`
- `crates/fx-gui/src/views/tabs/strip.rs`
- `crates/fx-gui/src/views/tabs/tests.rs`
- `crates/fx-gui/src/views/toolbar.rs`
- `crates/fx-gui/src/views/transfers.rs`
- `crates/fx-remote/src/s3/listing.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/session.rs` | wake, explorer, open |
| `crates/fx-app/src/columns.rs` | ListColumn, Modified, ALL, default_width, Size, ... |
| `crates/fx-app/src/explorer/archive.rs` | base, entry_stem, extract_to_folder, is_archive_row, rows, ... |
| `crates/fx-app/src/explorer/archive_tests.rs` | enter_archive, an_archive_bookmark_only_needs_the_file, session_and_bookmarks_accept_archive_locations, limits_come_from_the_settings_and_are_named, extracting_an_archive_file_never_overwrites, ... |
| `crates/fx-app/src/explorer/bookmarks.rs` | label, bookmark_available, add_bookmark, toggle_bookmark, toggle_bookmark_active, ... |
| `crates/fx-app/src/explorer/bulk_rename_tests.rs` | files, an_item_and_the_folder_around_it_are_renamed_together, explorer_in, root, to, ... |
| `crates/fx-app/src/explorer/cloud.rs` | rows_have_cloud, set_cloud_pin, rows, pin |
| `crates/fx-app/src/explorer/entries.rs` | open_in_new_tab, entry_path, activate, row, entry_kind, ... |
| `crates/fx-app/src/explorer/file_ops.rs` | overlaps, rows, w, fold_case, new_name, ... |
| `crates/fx-app/src/explorer/loading.rs` | w, index, apply_loads, index, w, ... |
| `crates/fx-app/src/explorer/mod.rs` | open_first_tab, restore_fallback, preload_tx, job_in_flight, root_notice_seen, ... |
| `crates/fx-app/src/explorer/notices.rs` | take_notice |
| `crates/fx-app/src/explorer/places.rs` | refresh_places, publish_places, refresh_portable_places, open_connected, take_places, ... |
| `crates/fx-app/src/explorer/preload.rs` | cancel_preload, maybe_preload, w |
| `crates/fx-app/src/explorer/previews.rs` | files_get_keys_and_their_thumbnails_arrive, thumb_key, row, want_thumbnails, px, ... |
| `crates/fx-app/src/explorer/properties.rs` | use_system_commands |
| `crates/fx-app/src/explorer/remote_tests.rs` | notices, server_tabs_are_not_restored_when_the_setting_is_off, bookmarks_search_thumbnails_and_archives_are_refused_on_server_tabs, ex, the_machine_chip_and_breadcrumbs_describe_a_server_tab, ... |
| `crates/fx-app/src/explorer/restore.rs` | TabChecked, is_dir, path, check_restored_tabs |
| `crates/fx-app/src/explorer/revalidate.rs` | checked, revalidate, apply_stat_checks, relist_if_current |
| `crates/fx-app/src/explorer/search.rs` | root_notice_due, new, toggle_search_case, search_rules_changed |
| `crates/fx-app/src/explorer/search_tests.rs` | explorer, show_hidden |
| `crates/fx-app/src/explorer/server_actions.rs` | provider_name, cancel_remote_navigation, id |
| `crates/fx-app/src/explorer/servers.rs` | apply_remote_events, apply_test_results |
| `crates/fx-app/src/explorer/session.rs` | save_state |
| `crates/fx-app/src/explorer/settings.rs` | settings, set_settings, settings |
| `crates/fx-app/src/explorer/suggestions.rs` | suggest_for, show_hidden, path, typed, folder, ... |
| `crates/fx-app/src/explorer/suggestions_tests.rs` | explorer_in, typed_paths_navigate_relative_to_the_current_folder, symlinks_count_only_when_they_lead_to_a_folder_or_archive, path, the_answer_is_reused_until_something_changes_and_the_folder_is_read_once, ... |
| `crates/fx-app/src/explorer/tab_groups_tests.rs` | bad_saved_groups_are_dropped_without_spoiling_the_state_file, groups_of_the_wrong_type_are_ignored, hand_edited_groups_never_spoil_the_state_file, path, state_of, ... |
| `crates/fx-app/src/explorer/tabs.rs` | active_index, forward, push_tab, move_tab_to_new_window, location, ... |
| `crates/fx-app/src/explorer/tests.rs` | start, explorer, preload_caches_subfolders_only, explorer, poll_reports_a_probe_of_the_places_and_a_vanished_tab, ... |
| `crates/fx-app/src/explorer/transfers.rs` | paste, paths, can_paste, copy_paths_to_clipboard, dest, ... |
| `crates/fx-app/src/explorer/tree.rs` | text, now, tree_type_ahead, roots |
| `crates/fx-app/src/explorer/watch.rs` | key, defer, tab_id, relist_tab, is_empty |
| `crates/fx-app/src/explorer/windows.rs` | open_window, set_window, id, win_mut, location, ... |
| `crates/fx-app/src/format.rs` | set_date_format, format |
| `crates/fx-app/src/ops.rs` | rename_never_replaces_an_existing_entry |
| `crates/fx-app/src/path_input.rs` | caption, loading, PathSuggestions, rows |
| `crates/fx-app/src/settings/archive.rs` | limits, default |
| `crates/fx-app/src/settings/columns.rs` | column_width, show_ext_column, move_column, column, visible_columns, ... |
| `crates/fx-app/src/settings/mod.rs` | path, date_format, tree_single_click, save, show_hidden, ... |
| `crates/fx-app/src/settings/paths.rs` | start_dir, settings, cli_arg |
| `crates/fx-app/src/state.rs` | load_from, path, sample, local, recent_local, ... |
| `crates/fx-app/src/tab.rs` | column, row_of_focus_name, Loading, selection_len, is_selected, ... |
| `crates/fx-app/src/view.rs` | list_column |
| `crates/fx-core/src/location.rs` | eq, as_local, other, is_remote |
| `crates/fx-core/src/location/tests.rs` | local_location_reads_as_a_plain_path_string, only_wpd_urls_in_a_path_become_remote |
| `crates/fx-gui/src/app.rs` | was_focused, row, track_focus, move_selection, ex, ... |
| `crates/fx-gui/src/command.rs` | explorer, can_extract |
| `crates/fx-gui/src/main.rs` | log_file, settings, None, prefer_x11, single_instance, ... |
| `crates/fx-gui/src/test_support.rs` | done, tag, wait_for, explorer, archive_explorer |
| `crates/fx-gui/src/views/bulk_rename/mod.rs` | submitted, ctx, explorer, open, persist, ... |
| `crates/fx-gui/src/views/compress.rs` | submit, paths, explorer, rows, explorer, ... |
| `crates/fx-gui/src/views/dialogs.rs` | explorer, transfer, rename_selection, ctx, conflict_pending, ... |
| `crates/fx-gui/src/views/entries.rs` | name, modifiers, entry_at, can_paste, out, ... |
| `crates/fx-gui/src/views/grid.rs` | explorer, scroll_to_selection, ui, actions, show |
| `crates/fx-gui/src/views/native_drag.rs` | paths, start |
| `crates/fx-gui/src/views/path_bar.rs` | is_stale, new, explorer, explorer |
| `crates/fx-gui/src/views/properties/mod.rs` | ctx, show |
| `crates/fx-gui/src/views/properties/tests.rs` | shown_windows_stay_until_they_are_dismissed |
| `crates/fx-gui/src/views/search/mod.rs` | take_reveal_scroll, explorer |
| `crates/fx-gui/src/views/search/results.rs` | row_height, explorer |
| `crates/fx-gui/src/views/server_sidebar.rs` | explorer, opens, resp |
| `crates/fx-gui/src/views/settings/mod.rs` | the_window_offers_apply_only_for_a_changed_draft |
| `crates/fx-gui/src/views/settings/rows.rs` | ui, f, column_check, column, label |
| `crates/fx-gui/src/views/sidebar.rs` | explorer, roots, places, ui, explorer, ... |
| `crates/fx-gui/src/views/table.rs` | table_builder, ui, ui, column_menu, row, ... |
| `crates/fx-gui/src/views/tabs/editor.rs` | explorer, group, actions, ctx, open, ... |
| `crates/fx-gui/src/views/tabs/intent.rs` | explorer, ctx, tab, new_group |
| `crates/fx-gui/src/views/tabs/mod.rs` | frame, style |
| `crates/fx-gui/src/views/tabs/strip.rs` | width, slots, reveal_active, explorer, ui, ... |
| `crates/fx-gui/src/views/tabs/tests.rs` | names, harness_of, explorer, an_unnamed_group_has_a_chip_too, explorer, ... |
| `crates/fx-gui/src/views/toolbar.rs` | actions, label, ui, actions, nav_buttons, ... |
| `crates/fx-gui/src/views/transfers.rs` | explorer, ui, st, show |
| `crates/fx-remote/src/s3/listing.rs` | path, exists |

## Entry Points

- `crates/fx-app/src/explorer/archive_tests.rs::compressing_selects_the_new_archive_and_keeps_old_ones`
- `crates/fx-app/src/explorer/tests.rs::paste_copies_and_cut_paste_moves_in_the_background`
- `crates/fx-app/src/explorer/archive_tests.rs::nothing_changes_an_archive`
- `crates/fx-app/src/explorer/archive_tests.rs::archives_are_browsed_like_folders`
- `crates/fx-app/src/explorer/tests.rs::windows_have_their_own_tabs_and_open_keeps_the_current_one`

## Connected Communities

- **src/explorer +30 dirs** (93 cross-edges)
- **src/explorer +4 dirs** (53 cross-edges)
- **fx-app/src · notify** (35 cross-edges)
- **src/explorer +10 dirs** (30 cross-edges)
- **src/views +10 dirs** (30 cross-edges)
- **src/properties +13 dirs** (27 cross-edges)
- **src/sftp +17 dirs** (18 cross-edges)
- **src/devices +10 dirs** (13 cross-edges)
- **fx-app/src +6 dirs · find** (10 cross-edges)
- **views/properties +4 dirs** (9 cross-edges)
- **fx-app/src · Tab** (9 cross-edges)
- **src/explorer +2 dirs · tree** (9 cross-edges)
- **src/settings · path** (7 cross-edges)
- **fx-app/src +6 dirs · FreeSpace** (7 cross-edges)
- **src/views +4 dirs · Action** (7 cross-edges)
- **views/search +9 dirs** (6 cross-edges)
- **src/explorer +5 dirs** (4 cross-edges)
- **fx-gui/src · dispatch** (4 cross-edges)
- **fx-app/src +5 dirs** (4 cross-edges)
- **src/meta +35 dirs** (4 cross-edges)
- **src/servers +3 dirs · Snapshot** (4 cross-edges)
- **views/tabs +1 dirs** (3 cross-edges)
- **fx-app/src · DirView** (3 cross-edges)
- **fx-app/src · FileClipboard** (3 cross-edges)
- **src/views +4 dirs · new** (3 cross-edges)
- **src/explorer · open_path** (3 cross-edges)
- **src/bulk_rename · path** (3 cross-edges)
- **fx-app/src +6 dirs · then** (3 cross-edges)
- **fx-app/src · load_remote_tab** (3 cross-edges)
- **fx-gui/src · Theme** (2 cross-edges)
- **copy/pipeline +36 dirs** (2 cross-edges)
- **src/settings +2 dirs** (2 cross-edges)
- **fx-app/src +4 dirs** (2 cross-edges)
- **src/explorer +3 dirs · build** (2 cross-edges)
- **fx-app/src +1 dirs · launch** (2 cross-edges)
- **fx-gui/src +2 dirs** (2 cross-edges)
- **src/explorer · modified** (2 cross-edges)
- **src/views · current_zoom** (2 cross-edges)
- **src/explorer +1 dirs · paint_cells** (1 cross-edges)
- **src/sys +6 dirs** (1 cross-edges)
- **fx-app/src · dismiss_transfer** (1 cross-edges)
- **views/connect +2 dirs** (1 cross-edges)
- **src/logging · is_own** (1 cross-edges)
- **views/bulk_rename +1 dirs · Session** (1 cross-edges)
- **fx-app/src +1 dirs · Place** (1 cross-edges)
- **src/views · width** (1 cross-edges)
- **src/servers +10 dirs** (1 cross-edges)
- **src/sys +16 dirs** (1 cross-edges)
- **views/properties · open** (1 cross-edges)
- **src/views · recording** (1 cross-edges)
- **fx-app/src · TreeNode** (1 cross-edges)
- **src/views · hovered** (1 cross-edges)
- **fx-app/src · lock** (1 cross-edges)
- **src/properties +6 dirs** (1 cross-edges)
- **src/views +1 dirs · ConflictAnswer** (1 cross-edges)
- **fx-gui/src · entry_cells** (1 cross-edges)
- **src/explorer · StatCheck** (1 cross-edges)
- **src/explorer · finish** (1 cross-edges)
- **src/views · Interaction** (1 cross-edges)
- **src/views +1 dirs · Glyph** (1 cross-edges)
- **fx-app/src +2 dirs · buttons** (1 cross-edges)
- **src/explorer · pin_all** (1 cross-edges)
- **src/s3 +15 dirs** (1 cross-edges)
- **fx-app/src · Remotes** (1 cross-edges)
- **src/bulk_rename · plan_with** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **views/settings · Category** (1 cross-edges)
- **src/explorer · resolve_missing** (1 cross-edges)
- **tests/http_stubs · last** (1 cross-edges)
- **src/properties +2 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-37")
explore(operation:"context", task:"understand src/explorer +13 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-app/src/explorer/archive_tests.rs::compressing_selects_the_new_archive_and_keeps_old_ones"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
