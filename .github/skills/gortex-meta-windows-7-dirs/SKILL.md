---
name: gortex-meta-windows-7-dirs
description: "Work in the meta/windows +7 dirs area — 231 symbols across 13 files (82% cohesion)"
---

# meta/windows +7 dirs

231 symbols | 13 files | 82% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/properties/security.rs`
- `crates/fx-app/src/properties/tests/security.rs`
- `crates/fx-app/src/properties/winpending.rs`
- `crates/fx-core/src/devices/gvfs/tests.rs`
- `crates/fx-core/src/meta/dacl.rs`
- `crates/fx-core/src/meta/dacl/tests.rs`
- `crates/fx-core/src/meta/winapply.rs`
- `crates/fx-core/src/meta/winapply/tests.rs`
- `crates/fx-core/src/meta/windows/file.rs`
- `crates/fx-core/src/meta/windows/mod.rs`
- `crates/fx-core/src/meta/windows/security.rs`
- `crates/fx-core/src/meta/windows/tests.rs`
- `crates/fx-core/src/search/query.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/properties/security.rs` | sid, sid, security, right_box, pending, ... |
| `crates/fx-app/src/properties/tests/security.rs` | dacl, sid, security, one_folder_that_hands_down_access_is_replaced_without_warning, account, ... |
| `crates/fx-app/src/properties/winpending.rs` | add, allow, sid, lists, edits, ... |
| `crates/fx-core/src/devices/gvfs/tests.rs` | discover_lists_entries_and_skips_names_it_cannot_read |
| `crates/fx-core/src/meta/dacl.rs` | applies_here, allows, has_own_entry, dacl, plan, ... |
| `crates/fx-core/src/meta/dacl/tests.rs` | n, an_unknown_entry_needs_at_least_its_header, malformed_lists_are_rejected, a_sid_is_written_like_windows_writes_it, granting_goes_before_inherited_entries_and_refusing_first, ... |
| `crates/fx-core/src/meta/winapply.rs` | WindowsChange, replace_children, acl, attributes |
| `crates/fx-core/src/meta/winapply/tests.rs` | refuse_everyone, replacing_is_refused_when_nothing_would_be_inherited, attributes, set, clear, ... |
| `crates/fx-core/src/meta/windows/file.rs` | attributes, path, path, streams |
| `crates/fx-core/src/meta/windows/mod.rs` | path, dacl, path, attributes |
| `crates/fx-core/src/meta/windows/security.rs` | path, protected, Descriptor, owner, code, ... |
| `crates/fx-core/src/meta/windows/tests.rs` | dir, replacing_drops_own_entries_inside, apply, a_file_is_described, file, ... |
| `crates/fx-core/src/search/query.rs` | char_len, glob, case_sensitive, glob_match, text, ... |

## Connected Communities

- **src/explorer +30 dirs** (10 cross-edges)
- **src/devices +10 dirs** (10 cross-edges)
- **src/properties +6 dirs** (9 cross-edges)
- **src/properties +13 dirs** (6 cross-edges)
- **meta/winapply** (4 cross-edges)
- **copy/pipeline +36 dirs** (4 cross-edges)
- **src/sftp +17 dirs** (3 cross-edges)
- **meta/windows · read** (2 cross-edges)
- **fx-app/src +6 dirs · find** (2 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **src/properties · Tri** (1 cross-edges)
- **src/meta · settings** (1 cross-edges)
- **properties/tests +3 dirs** (1 cross-edges)
- **src/explorer +4 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-184")
explore(operation:"context", task:"understand meta/windows +7 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
