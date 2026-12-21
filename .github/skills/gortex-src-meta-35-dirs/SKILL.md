---
name: gortex-src-meta-35-dirs
description: "Work in the src/meta +35 dirs area — 878 symbols across 104 files (67% cohesion)"
---

# src/meta +35 dirs

878 symbols | 104 files | 67% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/chain_tests.rs`
- `crates/fx-app/src/bulk_rename/meta.rs`
- `crates/fx-app/src/bulk_rename/meta_tests.rs`
- `crates/fx-app/src/bulk_rename/mod.rs`
- `crates/fx-app/src/bulk_rename/plan.rs`
- `crates/fx-app/src/bulk_rename/rule.rs`
- `crates/fx-app/src/bulk_rename/rule/compiled.rs`
- `crates/fx-app/src/bulk_rename/template.rs`
- `crates/fx-app/src/bulk_rename/test_support.rs`
- `crates/fx-app/src/columns.rs`
- `crates/fx-app/src/explorer/search.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/explorer/suggestions.rs`
- `crates/fx-app/src/explorer/tab_groups.rs`
- `crates/fx-app/src/explorer/watch.rs`
- `crates/fx-app/src/i18n.rs`
- `crates/fx-app/src/instance/windows.rs`
- `crates/fx-app/src/launch.rs`
- `crates/fx-app/src/ops.rs`
- `crates/fx-app/src/path_input.rs`
- `crates/fx-app/src/properties/apply.rs`
- `crates/fx-app/src/properties/macdetails.rs`
- `crates/fx-app/src/properties/model.rs`
- `crates/fx-app/src/properties/permissions.rs`
- `crates/fx-app/src/properties/sharedraft.rs`
- `crates/fx-app/src/properties/sharing.rs`
- `crates/fx-app/src/properties/tests/sharing.rs`
- `crates/fx-app/src/properties/winpending.rs`
- `crates/fx-app/src/servers/banner.rs`
- `crates/fx-app/src/servers/book.rs`
- `crates/fx-app/src/servers/draft.rs`
- `crates/fx-app/src/servers/entries.rs`
- `crates/fx-app/src/servers/menu.rs`
- `crates/fx-app/src/servers/path_bar.rs`
- `crates/fx-app/src/servers/terminal.rs`
- `crates/fx-app/src/settings/archive.rs`
- `crates/fx-app/src/settings/bulk_rename.rs`
- `crates/fx-app/src/settings/choices.rs`
- `crates/fx-app/src/settings/mod.rs`
- `crates/fx-app/src/settings/servers.rs`
- `crates/fx-app/src/state.rs`
- `crates/fx-app/src/tab_groups.rs`
- `crates/fx-app/src/transfers.rs`
- `crates/fx-app/src/view.rs`
- `crates/fx-cli/src/find.rs`
- `crates/fx-cli/src/main.rs`
- `crates/fx-core/src/cloud.rs`
- `crates/fx-core/src/cloud/tests.rs`
- `crates/fx-core/src/copy/mod.rs`
- `crates/fx-core/src/copy/pipeline/backend.rs`
- `crates/fx-core/src/copy/pipeline/links.rs`
- `crates/fx-core/src/copy/plan.rs`
- `crates/fx-core/src/copy/progress.rs`
- `crates/fx-core/src/copy/remote/route.rs`
- `crates/fx-core/src/devices/mod.rs`
- `crates/fx-core/src/devices/mountinfo.rs`
- `crates/fx-core/src/fs/mod.rs`
- `crates/fx-core/src/location/tests.rs`
- `crates/fx-core/src/meta/acl.rs`
- `crates/fx-core/src/meta/change.rs`
- `crates/fx-core/src/meta/chmod.rs`
- `crates/fx-core/src/meta/chmod/tests.rs`
- `crates/fx-core/src/meta/dacl.rs`
- `crates/fx-core/src/meta/filetype.rs`
- `crates/fx-core/src/meta/macmeta.rs`
- `crates/fx-core/src/meta/measure.rs`
- `crates/fx-core/src/meta/mod.rs`
- `crates/fx-core/src/meta/share/native.rs`
- `crates/fx-core/src/meta/share/samba.rs`
- `crates/fx-core/src/meta/streams.rs`
- `crates/fx-core/src/meta/winmeta.rs`
- `crates/fx-core/src/search/mod.rs`
- `crates/fx-core/src/search/query.rs`
- `crates/fx-core/src/sys/linux.rs`
- `crates/fx-core/src/tags/exif.rs`
- `crates/fx-core/src/tags/id3.rs`
- `crates/fx-gui/build.rs`
- `crates/fx-gui/src/action.rs`
- `crates/fx-gui/src/theme.rs`
- `crates/fx-gui/src/views/bulk_rename/mod.rs`
- `crates/fx-gui/src/views/bulk_rename/scope.rs`
- `crates/fx-gui/src/views/connect/form.rs`
- `crates/fx-gui/src/views/dnd.rs`
- `crates/fx-gui/src/views/search/mod.rs`
- `crates/fx-gui/src/views/servers_list.rs`
- `crates/fx-gui/src/views/settings/mod.rs`
- `crates/fx-gui/src/views/settings/rows.rs`
- `crates/fx-gui/src/views/sidebar.rs`
- `crates/fx-gui/src/views/tab_drag.rs`
- `crates/fx-gui/src/views/table.rs`
- `crates/fx-gui/src/views/tabs/editor.rs`
- `crates/fx-gui/src/views/tabs/layout.rs`
- `crates/fx-gui/src/views/transfers.rs`
- `crates/fx-gui/src/views/xdnd.rs`
- `crates/fx-remote/src/ftp/listing.rs`
- `crates/fx-remote/src/gdrive/api.rs`
- `crates/fx-remote/src/gdrive/errors.rs`
- `crates/fx-remote/src/gdrive/model.rs`
- `crates/fx-remote/src/gdrive/tree.rs`
- `crates/fx-remote/src/profile.rs`
- `crates/fx-remote/src/provider.rs`
- `crates/fx-remote/src/webdav/connect.rs`
- `crates/fx-remote/src/webdav/endpoint.rs`
- `crates/fx-remote/src/webdav/xml.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/chain_tests.rs` | number_saturates_instead_of_overflowing, numbers_use_start_step_digits_and_separator, only_the_last_dot_starts_the_extension |
| `crates/fx-app/src/bulk_rename/meta.rs` | exif_stamp, date, time, stamp |
| `crates/fx-app/src/bulk_rename/meta_tests.rs` | needs |
| `crates/fx-app/src/bulk_rename/mod.rs` | id3, Copy, dates, PartialEq, Eq, ... |
| `crates/fx-app/src/bulk_rename/plan.rs` | Serialize, from, all, needs, problems, ... |
| `crates/fx-app/src/bulk_rename/rule.rs` | InsertAt, Upper, End, Upper, Start, ... |
| `crates/fx-app/src/bulk_rename/rule/compiled.rs` | cur, needs, out, insert, run, ... |
| `crates/fx-app/src/bulk_rename/template.rs` | Camera, UnknownToken, value, expand, 0, ... |
| `crates/fx-app/src/bulk_rename/test_support.rs` | counter, name, rules, run_at |
| `crates/fx-app/src/columns.rs` | status, cloud_status_label |
| `crates/fx-app/src/explorer/search.rs` | SearchStart, Started, NeedsRootNotice |
| `crates/fx-app/src/explorer/servers.rs` | Navigate, Passive, Intent |
| `crates/fx-app/src/explorer/suggestions.rs` | current, show_hidden, Query, typed |
| `crates/fx-app/src/explorer/tab_groups.rs` | group_states |
| `crates/fx-app/src/explorer/watch.rs` | Changes, dirs, all |
| `crates/fx-app/src/i18n.rs` | W, language_round_trips_through_toml, l |
| `crates/fx-app/src/instance/windows.rs` | lock_path, pipe, Address, lock |
| `crates/fx-app/src/launch.rs` | UnknownOption, 0 |
| `crates/fx-app/src/ops.rs` | validate_name, name, NameError, Dot, validates_names, ... |
| `crates/fx-app/src/path_input.rs` | FolderIn, Recent, 0, SuggestionCaption |
| `crates/fx-app/src/properties/apply.rs` | flags_are_cleared_before_and_set_after_the_other_changes, Apply, flags, rename, change, ... |
| `crates/fx-app/src/properties/macdetails.rs` | unix |
| `crates/fx-app/src/properties/model.rs` | state, AccountRow, name, selected, RightBox, ... |
| `crates/fx-app/src/properties/permissions.rs` | Entry |
| `crates/fx-app/src/properties/sharedraft.rs` | settings, Draft, shared, SharePending, selected, ... |
| `crates/fx-app/src/properties/sharing.rs` | Mac, identity, grant_offered, System, draft, ... |
| `crates/fx-app/src/properties/tests/sharing.rs` | calls, Fake, refuses |
| `crates/fx-app/src/properties/winpending.rs` | WinPending, selected, added, attributes, acl |
| `crates/fx-app/src/servers/banner.rs` | note, message, ConnectionBanner, server, diagnostics |
| `crates/fx-app/src/servers/book.rs` | RecentServer, folder, server, opened |
| `crates/fx-app/src/servers/draft.rs` | endpoint, account_id, PlainHttp, PlainFtp, region, ... |
| `crates/fx-app/src/servers/entries.rs` | ServerRoot, saved, name, ServerEntry, id, ... |
| `crates/fx-app/src/servers/menu.rs` | Separator, ServerMenuContext, has_panes, enabled, kind, ... |
| `crates/fx-app/src/servers/path_bar.rs` | Crumb, location, label |
| `crates/fx-app/src/servers/terminal.rs` | MacOs, Linux, TerminalOs, Windows |
| `crates/fx-app/src/settings/archive.rs` | max_entries, max_total_gib, ArchiveSettings, max_ratio |
| `crates/fx-app/src/settings/bulk_rename.rs` | d, entry, BulkRenameSettings, presets, Preset, ... |
| `crates/fx-app/src/settings/choices.rs` | FolderOrder, Bottom, OverwriteIfNewer, c, Locale, ... |
| `crates/fx-app/src/settings/mod.rs` | Holder, order, the_old_drives_group_name_reads_as_devices |
| `crates/fx-app/src/settings/servers.rs` | keepalive_secs, tab_title, reopen, show_ssh_config_hosts, normalize, ... |
| `crates/fx-app/src/state.rs` | name, len, groups, active_tab, path, ... |
| `crates/fx-app/src/tab_groups.rs` | tabs, name, color, SavedGroup |
| `crates/fx-app/src/transfers.rs` | bytes, last, Rate, files |
| `crates/fx-app/src/view.rs` | ascending, SortSpec, column |
| `crates/fx-cli/src/find.rs` | search_options |
| `crates/fx-cli/src/main.rs` | Std, BackendArg, TwoPhase, TwoPhaseInode, ValueEnum, ... |
| `crates/fx-core/src/cloud.rs` | FreeUp, CloudPin, pinned_attributes, attributes, Local, ... |
| `crates/fx-core/src/cloud/tests.rs` | pinning_twice_changes_nothing, attributes, pin_bits_pick_always_keep_or_local, file, plain_files_and_folders_have_no_status, ... |
| `crates/fx-core/src/copy/mod.rs` | items, rdev, Meta, Request, kind, ... |
| `crates/fx-core/src/copy/pipeline/backend.rs` | warnings, cloned, Copied |
| `crates/fx-core/src/copy/pipeline/links.rs` | LinkGroups, slots, changed |
| `crates/fx-core/src/copy/plan.rs` | TwoPhase, Schedule, Streaming, Extent, None, ... |
| `crates/fx-core/src/copy/progress.rs` | disk_full, answers, deref, Skip, skip_disk_full, ... |
| `crates/fx-core/src/copy/remote/route.rs` | Route, Stream, ServerSide |
| `crates/fx-core/src/devices/mod.rs` | Windows, Os, Mac, Linux |
| `crates/fx-core/src/devices/mountinfo.rs` | dev, fstype, Mount, mount_point, source, ... |
| `crates/fx-core/src/fs/mod.rs` | start, FULL, len, ByteRange |
| `crates/fx-core/src/location/tests.rs` | server, State, here |
| `crates/fx-core/src/meta/acl.rs` | perms, entry, RawAcl, User, default, ... |
| `crates/fx-core/src/meta/change.rs` | apply, clear, ModeChange, only_named_bits_change, set, ... |
| `crates/fx-core/src/meta/chmod.rs` | without_old_set_id, Plan, inside, change, mode, ... |
| `crates/fx-core/src/meta/chmod/tests.rs` | only_unasked_set_id_bits_are_dropped |
| `crates/fx-core/src/meta/dacl.rs` | inherited, own, Granted |
| `crates/fx-core/src/meta/filetype.rs` | XdgDirs, config, data |
| `crates/fx-core/src/meta/macmeta.rs` | tags, volume, where_from, name, MacVolume, ... |
| `crates/fx-core/src/meta/measure.rs` | dirs, on_disk, unreadable, files, Tally, ... |
| `crates/fx-core/src/meta/mod.rs` | UnixMeta, gid, space, fs, block_size, ... |
| `crates/fx-core/src/meta/share/native.rs` | name, service_on, NativeShare, access |
| `crates/fx-core/src/meta/share/samba.rs` | 0, value, parse_info, 0, Full, ... |
| `crates/fx-core/src/meta/streams.rs` | zone, size, name, Stream |
| `crates/fx-core/src/meta/winmeta.rs` | links, attributes, streams, label, security, ... |
| `crates/fx-core/src/search/mod.rs` | UnreadableFolder, error, path |
| `crates/fx-core/src/search/query.rs` | Substring, 0, SearchOptions, Glob, case_sensitive, ... |
| `crates/fx-core/src/sys/linux.rs` | size, created, modified, Stat |
| `crates/fx-core/src/tags/exif.rs` | ExifTags, exif, minute, month, tags, ... |
| `crates/fx-core/src/tags/id3.rs` | artist, album, Id3Tags, year, title, ... |
| `crates/fx-gui/build.rs` | windows_icon |
| `crates/fx-gui/src/action.rs` | Tree, Listing, Pane |
| `crates/fx-gui/src/theme.rs` | Light, Base, Dark |
| `crates/fx-gui/src/views/bulk_rename/mod.rs` | Submit, Open, Outcome, Cancel |
| `crates/fx-gui/src/views/bulk_rename/scope.rs` | ui, order, order_combo |
| `crates/fx-gui/src/views/connect/form.rs` | Cancel, CancelSignIn, SignIn, Step, Save, ... |
| `crates/fx-gui/src/views/dnd.rs` | modifier, ctx, copying |
| `crates/fx-gui/src/views/search/mod.rs` | Done, start, RootNotice, Follow, explorer, ... |
| `crates/fx-gui/src/views/servers_list.rs` | Edit, Move, Remove, 0, New, ... |
| `crates/fx-gui/src/views/settings/mod.rs` | Outcome, done, apply |
| `crates/fx-gui/src/views/settings/rows.rs` | order, reopen, date_format_text, tab_title_text, Kind, ... |
| `crates/fx-gui/src/views/sidebar.rs` | RowKind, available, index, BookmarkRow |
| `crates/fx-gui/src/views/tab_drag.rs` | id, ctx, 0, Span, first, ... |
| `crates/fx-gui/src/views/table.rs` | density, row_height |
| `crates/fx-gui/src/views/tabs/editor.rs` | fresh, group, creating, State |
| `crates/fx-gui/src/views/tabs/layout.rs` | scrolls, Fit, widths |
| `crates/fx-gui/src/views/transfers.rs` | State, expanded |
| `crates/fx-gui/src/views/xdnd.rs` | Target, window, version |
| `crates/fx-remote/src/ftp/listing.rs` | Meta, kind, size, modified |
| `crates/fx-remote/src/gdrive/api.rs` | AboutUser, email_address, user, About |
| `crates/fx-remote/src/gdrive/errors.rs` | reason, error, ErrorEnvelope, ErrorBody, ErrorItem, ... |
| `crates/fx-remote/src/gdrive/model.rs` | Folder, File, of, Export, Opaque, ... |
| `crates/fx-remote/src/gdrive/tree.rs` | id, IdOnly |
| `crates/fx-remote/src/profile.rs` | WebDavPreset, Nextcloud, Generic |
| `crates/fx-remote/src/provider.rs` | ConnectReport, elapsed |
| `crates/fx-remote/src/webdav/connect.rs` | address, user, preset, full_address |
| `crates/fx-remote/src/webdav/endpoint.rs` | base, origin, Endpoint |
| `crates/fx-remote/src/webdav/xml.rs` | Href, Field, Length, Modified |

## Connected Communities

- **src/properties +13 dirs** (6 cross-edges)
- **src/explorer +30 dirs** (5 cross-edges)
- **fx-app/src · rep** (3 cross-edges)
- **src/devices +10 dirs** (3 cross-edges)
- **fx-app/src +6 dirs · then** (3 cross-edges)
- **bulk_rename/rule · push_first_or_rest** (2 cross-edges)
- **src/properties +2 dirs** (2 cross-edges)
- **fx-app/src +6 dirs · find** (2 cross-edges)
- **src/bulk_rename · write_date** (1 cross-edges)
- **src/bulk_rename +1 dirs · Parser** (1 cross-edges)
- **src/meta · the_owner_and_root_may_change** (1 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **src/views · rect** (1 cross-edges)
- **meta/share · from_letter** (1 cross-edges)
- **src/explorer +4 dirs** (1 cross-edges)
- **src/views +10 dirs** (1 cross-edges)
- **bulk_rename/rule · new** (1 cross-edges)
- **src/sftp +17 dirs** (1 cross-edges)
- **views/search +9 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-17")
explore(operation:"context", task:"understand src/meta +35 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
