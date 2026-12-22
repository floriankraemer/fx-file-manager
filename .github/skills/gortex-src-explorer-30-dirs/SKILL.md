---
name: gortex-src-explorer-30-dirs
description: "Work in the src/explorer +30 dirs area — 433 symbols across 72 files (55% cohesion)"
---

# src/explorer +30 dirs

433 symbols | 72 files | 55% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/meta_tests.rs`
- `crates/fx-app/src/bulk_rename/scope.rs`
- `crates/fx-app/src/explorer/archive.rs`
- `crates/fx-app/src/explorer/bookmarks.rs`
- `crates/fx-app/src/explorer/file_ops.rs`
- `crates/fx-app/src/explorer/preload.rs`
- `crates/fx-app/src/explorer/previews.rs`
- `crates/fx-app/src/explorer/remote_tests.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/explorer/session.rs`
- `crates/fx-app/src/explorer/suggestions.rs`
- `crates/fx-app/src/explorer/tab_groups_tests.rs`
- `crates/fx-app/src/explorer/tests.rs`
- `crates/fx-app/src/explorer/tree.rs`
- `crates/fx-app/src/explorer/watch.rs`
- `crates/fx-app/src/free_space.rs`
- `crates/fx-app/src/i18n.rs`
- `crates/fx-app/src/instance/protocol.rs`
- `crates/fx-app/src/instance/tests.rs`
- `crates/fx-app/src/instance/unix.rs`
- `crates/fx-app/src/instance/windows.rs`
- `crates/fx-app/src/jobs.rs`
- `crates/fx-app/src/logging/mod.rs`
- `crates/fx-app/src/ops.rs`
- `crates/fx-app/src/path_input.rs`
- `crates/fx-app/src/rename_order.rs`
- `crates/fx-app/src/rename_order/tests.rs`
- `crates/fx-app/src/servers/terminal.rs`
- `crates/fx-app/src/settings/mod.rs`
- `crates/fx-app/src/settings/paths.rs`
- `crates/fx-app/src/state.rs`
- `crates/fx-app/src/tab.rs`
- `crates/fx-app/src/tab_groups.rs`
- `crates/fx-app/src/temp.rs`
- `crates/fx-app/src/thumbnails.rs`
- `crates/fx-app/src/transfers.rs`
- `crates/fx-core/src/copy/pipeline/mod.rs`
- `crates/fx-core/src/copy/pipeline/moves.rs`
- `crates/fx-core/src/copy/pipeline/two_phase.rs`
- `crates/fx-core/src/copy/plan.rs`
- `crates/fx-core/src/devices/mountinfo/tests.rs`
- `crates/fx-core/src/devices/windows.rs`
- `crates/fx-core/src/location.rs`
- `crates/fx-core/src/location/tests.rs`
- `crates/fx-core/src/meta/acl.rs`
- `crates/fx-core/src/meta/filetype.rs`
- `crates/fx-core/src/meta/filetype/tests.rs`
- `crates/fx-core/src/meta/share/native.rs`
- `crates/fx-core/src/meta/winmeta.rs`
- `crates/fx-core/src/remote_path.rs`
- `crates/fx-core/src/storage.rs`
- `crates/fx-core/src/sys/linux.rs`
- `crates/fx-core/src/sys/windows_copy.rs`
- `crates/fx-core/tests/copy.rs`
- `crates/fx-gui/build.rs`
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/clipboard/text.rs`
- `crates/fx-gui/src/command.rs`
- `crates/fx-gui/src/theme.rs`
- `crates/fx-gui/src/views/search/results.rs`
- `crates/fx-gui/src/views/server_sidebar.rs`
- `crates/fx-gui/src/views/settings/keyboard.rs`
- `crates/fx-gui/src/views/settings/rows.rs`
- `crates/fx-gui/src/views/tabs/layout.rs`
- `crates/fx-gui/src/views/tabs/strip.rs`
- `crates/fx-remote/src/paste.rs`
- `crates/fx-remote/src/s3/keys.rs`
- `crates/fx-remote/src/s3/listing.rs`
- `crates/fx-remote/src/sftp/terminal.rs`
- `crates/fx-remote/src/webdav/endpoint.rs`
- `crates/fx-thumbs/src/freedesktop.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/meta_tests.rs` | many_paths_arrive_in_several_batches |
| `crates/fx-app/src/bulk_rename/scope.rs` | into_names, dirs |
| `crates/fx-app/src/explorer/archive.rs` | paths, archive_parents |
| `crates/fx-app/src/explorer/bookmarks.rs` | available, BookmarkChecked, paths, spawn_bookmark_checks, path |
| `crates/fx-app/src/explorer/file_ops.rs` | outcome, removed, reload_touched_trees, names_to_select_in, dir, ... |
| `crates/fx-app/src/explorer/preload.rs` | preload_targets, window |
| `crates/fx-app/src/explorer/previews.rs` | take_thumbnails |
| `crates/fx-app/src/explorer/remote_tests.rs` | entry_paths_name_the_entry_exactly_even_with_odd_characters |
| `crates/fx-app/src/explorer/server_actions.rs` | id, disconnect_impact |
| `crates/fx-app/src/explorer/servers.rs` | server, tab_ids_on |
| `crates/fx-app/src/explorer/session.rs` | restorable_tabs, saved |
| `crates/fx-app/src/explorer/suggestions.rs` | dir, list_folders, limits |
| `crates/fx-app/src/explorer/tab_groups_tests.rs` | dir, check_invariant, a_missing_tab_folder_prunes_its_group, tabs, explorer, ... |
| `crates/fx-app/src/explorer/tests.rs` | surviving_parent_is_derived_without_touching_the_filesystem |
| `crates/fx-app/src/explorer/tree.rs` | reload_tree, load_trees, paths |
| `crates/fx-app/src/explorer/watch.rs` | dir, sync_watches, apply_dir_changes, relist_dir |
| `crates/fx-app/src/free_space.rs` | drives_holding, paths, drives |
| `crates/fx-app/src/i18n.rs` | at, groups, lang, flatten, expected_forms, ... |
| `crates/fx-app/src/instance/protocol.rs` | decode, bytes, path, encode |
| `crates/fx-app/src/instance/tests.rs` | simultaneous_launches_leave_exactly_one_primary |
| `crates/fx-app/src/instance/unix.rs` | of_user |
| `crates/fx-app/src/instance/windows.rs` | of_user |
| `crates/fx-app/src/jobs.rs` | dirs |
| `crates/fx-app/src/logging/mod.rs` | platform_log_dir, platform_log_dir |
| `crates/fx-app/src/ops.rs` | renames, done, execute, roll_back, first_existing_target, ... |
| `crates/fx-app/src/path_input.rs` | recency_orders_recent_folders_among_themselves, name, folder, find_ignoring_case, hidden, ... |
| `crates/fx-app/src/rename_order.rs` | dirs_deepest_first, renames |
| `crates/fx-app/src/rename_order/tests.rs` | to, rebase_below, from, disk |
| `crates/fx-app/src/servers/terminal.rs` | available, ssh, windows_launch |
| `crates/fx-app/src/settings/mod.rs` | themes_dir |
| `crates/fx-app/src/settings/paths.rs` | home_dir, config_dir, config_dir, config_dir |
| `crates/fx-app/src/state.rs` | location, drop_unstorable, storable, T, valid_entries, ... |
| `crates/fx-app/src/tab.rs` | take_visit, shown, filter |
| `crates/fx-app/src/tab_groups.rs` | D, deserializer, or_default, T |
| `crates/fx-app/src/temp.rs` | aged, sweep_open_temp_dirs, meta, path, read_only, ... |
| `crates/fx-app/src/thumbnails.rs` | take |
| `crates/fx-app/src/transfers.rs` | wake, log_finished, is_empty, on_server, poll, ... |
| `crates/fx-core/src/copy/pipeline/mod.rs` | log_summary, items, groups, clean, sh, ... |
| `crates/fx-core/src/copy/pipeline/moves.rs` | flush_destinations, link_rewritten, clean, src, items, ... |
| `crates/fx-core/src/copy/pipeline/two_phase.rs` | name, prefetch, dir |
| `crates/fx-core/src/copy/plan.rs` | extent_sharing_methods_count_as_clones |
| `crates/fx-core/src/devices/mountinfo/tests.rs` | a_fixed_disk_the_kernel_flags_removable_is_upgraded |
| `crates/fx-core/src/devices/windows.rs` | letters_not_in, free_drive_letters, used |
| `crates/fx-core/src/location.rs` | title |
| `crates/fx-core/src/location/tests.rs` | remote, url, server_only_url_means_root, remote_location_displays_and_parses_back, remote_parent_stops_at_root |
| `crates/fx-core/src/meta/acl.rs` | parse_macos_entry, text, text_that_is_not_a_macos_acl_has_no_rows, macos_entries_show_who_and_what, parse_macos_acl, ... |
| `crates/fx-core/src/meta/filetype.rs` | var, from_env |
| `crates/fx-core/src/meta/filetype/tests.rs` | list, env, paths, pairs, defaults_follow_home_and_empty_variables_are_unset, ... |
| `crates/fx-core/src/meta/share/native.rs` | path, path, text, parse_windows, windows_path |
| `crates/fx-core/src/meta/winmeta.rs` | block, unit, a_value_outside_empty_or_misaligned_is_refused, units_inside, len, ... |
| `crates/fx-core/src/remote_path.rs` | components, file_name |
| `crates/fx-core/src/storage.rs` | is_networked, network_and_remote_are_networked |
| `crates/fx-core/src/sys/linux.rs` | i, cnames, strategy, dirfd, get, ... |
| `crates/fx-core/src/sys/windows_copy.rs` | dst, target, src_dir, junction_buffer, volume_mount_points_are_not_junction_targets, ... |
| `crates/fx-core/tests/copy.rs` | check, dst, src |
| `crates/fx-gui/build.rs` | main, dir, secs, git, rel, ... |
| `crates/fx-gui/src/app.rs` | index, actions, ex, index, handle_keys, ... |
| `crates/fx-gui/src/clipboard/text.rs` | system_text |
| `crates/fx-gui/src/command.rs` | command, id, Shortcut, group, specific_modifiers_come_first_and_conflicts_are_found, ... |
| `crates/fx-gui/src/theme.rs` | system_font_families, builtin_ids_are_unique_and_include_default |
| `crates/fx-gui/src/views/search/results.rs` | a_match_splits_the_name_into_three_runs, no_match_keeps_the_name_whole, a_range_inside_a_char_or_past_the_end_is_ignored, name, a_match_at_the_edges_leaves_no_empty_runs, ... |
| `crates/fx-gui/src/views/server_sidebar.rs` | path_within, path, root |
| `crates/fx-gui/src/views/settings/keyboard.rs` | st, shortcut_cell, ctx, selected, finish_recording, ... |
| `crates/fx-gui/src/views/settings/rows.rs` | ui, font_list, filter_id, family, open_themes_dir, ... |
| `crates/fx-gui/src/views/tabs/layout.rs` | fit, natural, below_the_minimum_the_strip_scrolls, cap, widths, ... |
| `crates/fx-gui/src/views/tabs/strip.rs` | row, explorer, ui, plan |
| `crates/fx-remote/src/paste.rs` | unc, text, unc_share, smb_share, share, ... |
| `crates/fx-remote/src/s3/keys.rs` | name, an_empty_alias_base_is_not_an_alias, display_aliases_name_their_base, alias_base |
| `crates/fx-remote/src/s3/listing.rs` | collect, dir |
| `crates/fx-remote/src/sftp/terminal.rs` | shell_path, quote, text, dir |
| `crates/fx-remote/src/webdav/endpoint.rs` | root_segments, root |
| `crates/fx-thumbs/src/freedesktop.rs` | thread_id, user |

## Entry Points

- `crates/fx-app/src/temp.rs::only_old_folders_of_ours_are_swept_and_links_are_not_followed`

## Connected Communities

- **src/explorer +13 dirs** (18 cross-edges)
- **src/properties +13 dirs** (11 cross-edges)
- **copy/pipeline +36 dirs** (10 cross-edges)
- **fx-app/src · split** (7 cross-edges)
- **fx-app/src · push** (7 cross-edges)
- **src/devices +10 dirs** (6 cross-edges)
- **fx-app/src +6 dirs · find** (5 cross-edges)
- **fx-app/src +6 dirs · then** (5 cross-edges)
- **src/meta +5 dirs** (4 cross-edges)
- **src/explorer +4 dirs** (4 cross-edges)
- **src/sftp +17 dirs** (4 cross-edges)
- **fx-core · error_count** (3 cross-edges)
- **fx-app/src +4 dirs** (3 cross-edges)
- **src/copy +2 dirs · Shared** (3 cross-edges)
- **src/explorer +5 dirs** (3 cross-edges)
- **src/servers +3 dirs · Snapshot** (3 cross-edges)
- **src/views +10 dirs** (3 cross-edges)
- **src/views · Intent** (3 cross-edges)
- **meta/windows +7 dirs** (3 cross-edges)
- **fx-gui/src +2 dirs** (2 cross-edges)
- **src/bulk_rename · load** (2 cross-edges)
- **src/bulk_rename +7 dirs** (2 cross-edges)
- **src/instance +1 dirs · start_at** (2 cross-edges)
- **src/s3 +15 dirs** (2 cross-edges)
- **src/sys +16 dirs** (2 cross-edges)
- **copy/pipeline · Top** (2 cross-edges)
- **src/archive +4 dirs** (2 cross-edges)
- **src/properties +6 dirs** (2 cross-edges)
- **fx-app/src +5 dirs** (2 cross-edges)
- **src/explorer +10 dirs** (2 cross-edges)
- **fx-app/src +2 dirs · buttons** (1 cross-edges)
- **src/explorer +2 dirs · tree** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **views/settings · Category** (1 cross-edges)
- **fx-app/src · Tab** (1 cross-edges)
- **fx-app/src · extension** (1 cross-edges)
- **src/sys · system_time** (1 cross-edges)
- **fx-app/src · lock** (1 cross-edges)
- **fx-app/src +3 dirs** (1 cross-edges)
- **copy/pipeline · copy_in_order** (1 cross-edges)
- **tests/http_stubs · last** (1 cross-edges)
- **fx-gui/src · Theme** (1 cross-edges)
- **fx-core/src · path** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **fx-gui/src · load_font** (1 cross-edges)
- **src/copy +4 dirs** (1 cross-edges)
- **fx-app/src · only_shared_hdd_or_usb_volumes_…** (1 cross-edges)
- **copy/pipeline +1 dirs · request** (1 cross-edges)
- **src/bulk_rename · path** (1 cross-edges)
- **meta/share · Level** (1 cross-edges)
- **views/search +9 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-392")
explore(operation:"context", task:"understand src/explorer +30 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-app/src/temp.rs::only_old_folders_of_ours_are_swept_and_links_are_not_followed"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
