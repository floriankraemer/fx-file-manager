---
name: gortex-src-properties-13-dirs
description: "Work in the src/properties +13 dirs area — 531 symbols across 41 files (76% cohesion)"
---

# src/properties +13 dirs

531 symbols | 41 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/mod.rs`
- `crates/fx-app/src/columns.rs`
- `crates/fx-app/src/explorer/file_ops.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/i18n.rs`
- `crates/fx-app/src/ops.rs`
- `crates/fx-app/src/place_group.rs`
- `crates/fx-app/src/places.rs`
- `crates/fx-app/src/properties/attributes.rs`
- `crates/fx-app/src/properties/details.rs`
- `crates/fx-app/src/properties/edit.rs`
- `crates/fx-app/src/properties/general.rs`
- `crates/fx-app/src/properties/macdetails.rs`
- `crates/fx-app/src/properties/mod.rs`
- `crates/fx-app/src/properties/model.rs`
- `crates/fx-app/src/properties/multi.rs`
- `crates/fx-app/src/properties/permissions.rs`
- `crates/fx-app/src/properties/security.rs`
- `crates/fx-app/src/properties/sharedraft.rs`
- `crates/fx-app/src/properties/sharing.rs`
- `crates/fx-app/src/properties/subject.rs`
- `crates/fx-app/src/properties/tabs.rs`
- `crates/fx-app/src/properties/tests/sharing.rs`
- `crates/fx-app/src/properties/tests/window.rs`
- `crates/fx-app/src/properties/winpending.rs`
- `crates/fx-app/src/servers/draft_tests.rs`
- `crates/fx-app/src/servers/ssh_config.rs`
- `crates/fx-app/src/servers/suggest_tests.rs`
- `crates/fx-app/src/servers/terminal.rs`
- `crates/fx-app/src/servers/views_tests.rs`
- `crates/fx-app/src/transfers.rs`
- `crates/fx-core/src/devices/linux.rs`
- `crates/fx-core/src/devices/mountinfo.rs`
- `crates/fx-core/src/fs/local/tests.rs`
- `crates/fx-core/src/listing.rs`
- `crates/fx-core/src/meta/change.rs`
- `crates/fx-core/src/meta/mod.rs`
- `crates/fx-core/src/meta/share/samba.rs`
- `crates/fx-core/src/sys/linux.rs`
- `crates/fx-gui/src/views/connect/gdrive.rs`
- `crates/fx-remote/src/secrets.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/mod.rs` | any |
| `crates/fx-app/src/columns.rs` | label, header |
| `crates/fx-app/src/explorer/file_ops.rs` | check_bulk_rename, renames |
| `crates/fx-app/src/explorer/server_actions.rs` | id, report_terminal_error, open_ssh_terminal, message |
| `crates/fx-app/src/i18n.rs` | key, t |
| `crates/fx-app/src/ops.rs` | f, fmt |
| `crates/fx-app/src/place_group.rs` | title |
| `crates/fx-app/src/places.rs` | relabel_places, relabel_translates_only_the_home_place, places |
| `crates/fx-app/src/properties/attributes.rs` | system, items, metas, subjects, meta, ... |
| `crates/fx-app/src/properties/details.rs` | attributes, volume, stream, windows_items, version, ... |
| `crates/fx-app/src/properties/edit.rs` | is_empty |
| `crates/fx-app/src/properties/general.rs` | volume, totals, size, pending, sizes, ... |
| `crates/fx-app/src/properties/macdetails.rs` | others, mac, volume, items, others, ... |
| `crates/fx-app/src/properties/mod.rs` | run, paths, Reading, 0, can_rename, ... |
| `crates/fx-app/src/properties/model.rs` | label, Buttons, Attributes, CopyButton, value, ... |
| `crates/fx-app/src/properties/multi.rs` | general, subjects, sizes, item_size, subjects, ... |
| `crates/fx-app/src/properties/permissions.rs` | pending, meta, symbolic_row, enabled, entries, ... |
| `crates/fx-app/src/properties/security.rs` | lists, list, account_list, name, subjects, ... |
| `crates/fx-app/src/properties/sharedraft.rs` | samba, problem, pending, path |
| `crates/fx-app/src/properties/sharing.rs` | name, name, view, host, host, ... |
| `crates/fx-app/src/properties/subject.rs` | described, path, globs, path, language, ... |
| `crates/fx-app/src/properties/tabs.rs` | permissions, content, subject, single |
| `crates/fx-app/src/properties/tests/sharing.rs` | only_members_of_the_samba_group_count_as_such |
| `crates/fx-app/src/properties/tests/window.rs` | a_cancelled_reading_delivers_nothing |
| `crates/fx-app/src/properties/winpending.rs` | List, changes_lists, lists |
| `crates/fx-app/src/servers/draft_tests.rs` | every_error_has_its_own_catalog_key |
| `crates/fx-app/src/servers/ssh_config.rs` | read_ssh_config_hosts, text, parse_ssh_config_hosts |
| `crates/fx-app/src/servers/suggest_tests.rs` | ssh_config_without_hosts_gives_none, ssh_config_hosts_skip_patterns_negations_and_repeats |
| `crates/fx-app/src/servers/terminal.rs` | on_path, name |
| `crates/fx-app/src/servers/views_tests.rs` | on_path_finds_a_known_program_and_rejects_nonsense |
| `crates/fx-app/src/transfers.rs` | active |
| `crates/fx-core/src/devices/linux.rs` | source, sysfs_removable |
| `crates/fx-core/src/devices/mountinfo.rs` | hidden, path |
| `crates/fx-core/src/fs/local/tests.rs` | entry_kinds_are_told_apart |
| `crates/fx-core/src/listing.rs` | cloud, modified, Entry, name_off, inode, ... |
| `crates/fx-core/src/meta/change.rs` | uid, groups, Identity |
| `crates/fx-core/src/meta/mod.rs` | xattrs, _entry, volume, selinux, _path, ... |
| `crates/fx-core/src/meta/share/samba.rs` | 0, path, all, a, Name, ... |
| `crates/fx-core/src/sys/linux.rs` | entries |
| `crates/fx-gui/src/views/connect/gdrive.rs` | waiting, failed, View |
| `crates/fx-remote/src/secrets.rs` | server, entry, name |

## Connected Communities

- **src/explorer +30 dirs** (60 cross-edges)
- **fx-app/src +5 dirs** (21 cross-edges)
- **src/properties +6 dirs** (7 cross-edges)
- **src/sftp +17 dirs** (7 cross-edges)
- **fx-app/src +6 dirs · find** (6 cross-edges)
- **fx-app/src +6 dirs · then** (5 cross-edges)
- **meta/windows +7 dirs** (5 cross-edges)
- **properties/tests +3 dirs** (4 cross-edges)
- **src/properties +2 dirs** (3 cross-edges)
- **fx-app/src +4 dirs** (3 cross-edges)
- **src/properties · change** (3 cross-edges)
- **copy/pipeline +36 dirs** (2 cross-edges)
- **src/meta · the_owner_and_root_may_change** (2 cross-edges)
- **src/properties · Tri** (2 cross-edges)
- **src/properties +4 dirs · switch** (1 cross-edges)
- **src/sftp +1 dirs** (1 cross-edges)
- **src/properties +4 dirs · Runner** (1 cross-edges)
- **src/meta · description** (1 cross-edges)
- **src/properties +1 dirs · change** (1 cross-edges)
- **src/servers +10 dirs** (1 cross-edges)
- **src/archive +5 dirs** (1 cross-edges)
- **src/meta · mime_for** (1 cross-edges)
- **src/meta · put** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **fx-app/src · render** (1 cross-edges)
- **src/devices +10 dirs** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-64")
explore(operation:"context", task:"understand src/properties +13 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
