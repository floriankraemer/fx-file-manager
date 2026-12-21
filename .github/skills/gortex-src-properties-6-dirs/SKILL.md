---
name: gortex-src-properties-6-dirs
description: "Work in the src/properties +6 dirs area — 435 symbols across 28 files (79% cohesion)"
---

# src/properties +6 dirs

435 symbols | 28 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/diff.rs`
- `crates/fx-app/src/bulk_rename/mod.rs`
- `crates/fx-app/src/bulk_rename/scope.rs`
- `crates/fx-app/src/bulk_rename/test_support.rs`
- `crates/fx-app/src/explorer/properties.rs`
- `crates/fx-app/src/properties/apply.rs`
- `crates/fx-app/src/properties/attributes.rs`
- `crates/fx-app/src/properties/editing.rs`
- `crates/fx-app/src/properties/mod.rs`
- `crates/fx-app/src/properties/model.rs`
- `crates/fx-app/src/properties/sharedraft.rs`
- `crates/fx-app/src/properties/shareedit.rs`
- `crates/fx-app/src/properties/sharing.rs`
- `crates/fx-app/src/properties/tests/apply.rs`
- `crates/fx-app/src/properties/tests/fixtures.rs`
- `crates/fx-app/src/properties/tests/mac.rs`
- `crates/fx-app/src/properties/tests/permissions.rs`
- `crates/fx-app/src/properties/tests/rows.rs`
- `crates/fx-app/src/properties/tests/security.rs`
- `crates/fx-app/src/properties/tests/sharing.rs`
- `crates/fx-app/src/properties/tests/window.rs`
- `crates/fx-app/src/properties/totals.rs`
- `crates/fx-app/src/properties/winedit.rs`
- `crates/fx-core/src/meta/macmeta/tests.rs`
- `crates/fx-core/src/meta/winapply.rs`
- `crates/fx-gui/src/views/properties/rows.rs`
- `crates/fx-gui/src/views/properties/sharing.rs`
- `crates/fx-gui/src/views/properties/widgets.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/diff.rs` | changed_ranges, old, new |
| `crates/fx-app/src/bulk_rename/mod.rs` | Item, path, is_dir |
| `crates/fx-app/src/bulk_rename/scope.rs` | poll |
| `crates/fx-app/src/bulk_rename/test_support.rs` | dir, path |
| `crates/fx-app/src/explorer/properties.rs` | settle_properties, open_properties, paths, properties |
| `crates/fx-app/src/properties/apply.rs` | current, path, ShareJob, commands, wanted |
| `crates/fx-app/src/properties/attributes.rs` | change_mut, pending, toggle_attribute, flags_change, pending, ... |
| `crates/fx-app/src/properties/editing.rs` | gid, applied, bit, text, applied, ... |
| `crates/fx-app/src/properties/mod.rs` | totals, 0, renamed_draft, control, Properties, ... |
| `crates/fx-app/src/properties/model.rs` | SharingSettings, NetworkCenter, Remove, SharingDialog, Unblock, ... |
| `crates/fx-app/src/properties/sharedraft.rs` | draft, pending, samba, path |
| `crates/fx-app/src/properties/shareedit.rs` | set_member_access, commands, open_system, select_member, name, ... |
| `crates/fx-app/src/properties/sharing.rs` | 0, Native, 1, 0, Samba, ... |
| `crates/fx-app/src/properties/tests/apply.rs` | a_link_cannot_be_edited, another_own_group_is_applied, done, saying_no_writes_nothing_and_keeps_the_changes, closing_without_applying_writes_nothing, ... |
| `crates/fx-app/src/properties/tests/fixtures.rs` | special, items |
| `crates/fx-app/src/properties/tests/mac.rs` | dir, a_clicked_flag_is_pending_until_clicked_back, properties, failures_to_write_flags_and_marks_are_reported, open, ... |
| `crates/fx-app/src/properties/tests/permissions.rs` | items, enabled |
| `crates/fx-app/src/properties/tests/rows.rs` | totals_snapshot_the_tally_and_add_up |
| `crates/fx-app/src/properties/tests/security.rs` | unblock_removes_the_mark_and_reports_a_missing_one, attributes_show_with_system_fixed_and_can_be_changed_and_restored, lookup, properties, details_show_identity_version_and_streams, ... |
| `crates/fx-app/src/properties/tests/sharing.rs` | system, a_refused_share_keeps_the_draft, a_failed_share_grants_nothing, folder, a_windows_dialog_that_cannot_be_shown_is_reported, ... |
| `crates/fx-app/src/properties/tests/window.rs` | an_untouched_or_unusable_name_cannot_be_applied, the_listing_follows_a_rename, paths, a_folder_is_read_and_counted_in_the_background, a_vanished_entry_says_why, ... |
| `crates/fx-app/src/properties/totals.rs` | unreadable, Totals, done, on_disk, done, ... |
| `crates/fx-app/src/properties/winedit.rs` | press, cancel_lookup, allow, show_native_security, failed, ... |
| `crates/fx-core/src/meta/macmeta/tests.rs` | 0, Fake |
| `crates/fx-core/src/meta/winapply.rs` | is_empty |
| `crates/fx-gui/src/views/properties/rows.rs` | properties, label, item, value, ui, ... |
| `crates/fx-gui/src/views/properties/sharing.rs` | which, label, ui, properties, members, ... |
| `crates/fx-gui/src/views/properties/widgets.rs` | label, ui, ui, value, choice, ... |

## Entry Points

- `crates/fx-app/src/properties/tests/security.rs::accounts_are_added_by_name_selected_and_removed`
- `crates/fx-app/src/properties/tests/security.rs::details_show_identity_version_and_streams`
- `crates/fx-app/src/properties/tests/window.rs::a_folder_is_read_and_counted_in_the_background`
- `crates/fx-app/src/properties/tests/window.rs::the_listing_follows_a_rename`

## Connected Communities

- **properties/tests +3 dirs** (34 cross-edges)
- **src/properties +13 dirs** (26 cross-edges)
- **src/explorer +30 dirs** (19 cross-edges)
- **src/properties +4 dirs · switch** (17 cross-edges)
- **src/sftp +17 dirs** (15 cross-edges)
- **meta/windows +7 dirs** (13 cross-edges)
- **fx-app/src +5 dirs** (11 cross-edges)
- **views/properties +4 dirs** (11 cross-edges)
- **src/devices +10 dirs** (8 cross-edges)
- **src/explorer +13 dirs** (8 cross-edges)
- **src/meta · settings** (7 cross-edges)
- **src/views +10 dirs** (6 cross-edges)
- **fx-app/src +6 dirs · find** (5 cross-edges)
- **fx-app/src · notify** (3 cross-edges)
- **fx-app/src +6 dirs · then** (3 cross-edges)
- **src/views +4 dirs · new** (2 cross-edges)
- **views/properties · state_box** (2 cross-edges)
- **views/properties · copy_button** (2 cross-edges)
- **copy/pipeline +36 dirs** (2 cross-edges)
- **views/properties · matrix_row** (1 cross-edges)
- **src/properties · Tri** (1 cross-edges)
- **views/properties +1 dirs** (1 cross-edges)
- **views/properties · rights_row** (1 cross-edges)
- **tests/http_stubs · last** (1 cross-edges)
- **src/properties +1 dirs · run** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **src/properties · change** (1 cross-edges)
- **src/properties +1 dirs · change** (1 cross-edges)
- **src/views · width** (1 cross-edges)
- **src/explorer +10 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-68")
explore(operation:"context", task:"understand src/properties +6 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-app/src/properties/tests/security.rs::accounts_are_added_by_name_selected_and_removed"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
