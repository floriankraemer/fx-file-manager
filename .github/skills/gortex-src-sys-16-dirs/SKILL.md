---
name: gortex-src-sys-16-dirs
description: "Work in the src/sys +16 dirs area — 236 symbols across 31 files (65% cohesion)"
---

# src/sys +16 dirs

236 symbols | 31 files | 65% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/scope.rs`
- `crates/fx-app/src/explorer/suggestions.rs`
- `crates/fx-app/src/tree.rs`
- `crates/fx-app/src/view.rs`
- `crates/fx-cli/src/main.rs`
- `crates/fx-cli/src/remote.rs`
- `crates/fx-core/src/archive/source.rs`
- `crates/fx-core/src/copy/pipeline/preflight.rs`
- `crates/fx-core/src/fs/local.rs`
- `crates/fx-core/src/list.rs`
- `crates/fx-core/src/listing.rs`
- `crates/fx-core/src/meta/mod.rs`
- `crates/fx-core/src/meta/mode.rs`
- `crates/fx-core/src/meta/tests.rs`
- `crates/fx-core/src/portable/com.rs`
- `crates/fx-core/src/sort.rs`
- `crates/fx-core/src/sys/linux.rs`
- `crates/fx-core/src/sys/macos.rs`
- `crates/fx-core/src/sys/std_copy.rs`
- `crates/fx-core/src/sys/std_fs.rs`
- `crates/fx-core/src/sys/unix_copy.rs`
- `crates/fx-core/src/sys/windows.rs`
- `crates/fx-core/src/walk.rs`
- `crates/fx-core/tests/oracle.rs`
- `crates/fx-core/tests/search.rs`
- `crates/fx-gui/src/views/search/results.rs`
- `crates/fx-gui/src/views/table.rs`
- `crates/fx-remote/src/ftp/listing.rs`
- `crates/fx-remote/src/gdrive/listing.rs`
- `crates/fx-remote/src/sftp/listing.rs`
- `crates/fx-remote/src/sftp/ops.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/scope.rs` | dir, listing, directory |
| `crates/fx-app/src/explorer/suggestions.rs` | listing, dir, entry, is_archive |
| `crates/fx-app/src/tree.rs` | dir, listing, is_folder, entry |
| `crates/fx-app/src/view.rs` | counts_every_kind, compare, Size, build_order, none_last, ... |
| `crates/fx-cli/src/main.rs` | kind, kind_char |
| `crates/fx-cli/src/remote.rs` | walk_fs, list, path, on_entry, root, ... |
| `crates/fx-core/src/archive/source.rs` | entry, R, entry, tar_entry, zip_entry |
| `crates/fx-core/src/copy/pipeline/preflight.rs` | t, entry_kind |
| `crates/fx-core/src/fs/local.rs` | kind_of, file_type |
| `crates/fx-core/src/list.rs` | storage, listing, Listed, strategy, path, ... |
| `crates/fx-core/src/listing.rs` | has_cloud, names, Dir, Listing, inode, ... |
| `crates/fx-core/src/meta/mod.rs` | path, meta, kind_of, read, add_attributes, ... |
| `crates/fx-core/src/meta/mode.rs` | triplet, symbolic_shows_each_bit_in_its_place, the_type_letter_follows_the_kind, special, symbolic, ... |
| `crates/fx-core/src/meta/tests.rs` | the_size_on_disk_counts_whole_blocks, the_volume_of_a_file_is_probed_at_its_folder |
| `crates/fx-core/src/portable/com.rs` | kind_of, item |
| `crates/fx-core/src/sort.rs` | sort, dirs_first, listing |
| `crates/fx-core/src/sys/linux.rs` | len, enumerate, f, fd, metadata, ... |
| `crates/fx-core/src/sys/macos.rs` | push, p, entry_kind, vtype, dir, ... |
| `crates/fx-core/src/sys/std_copy.rs` | t, kind_of |
| `crates/fx-core/src/sys/std_fs.rs` | metadata, dir, enumerate, _strategy, out |
| `crates/fx-core/src/sys/unix_copy.rs` | kind_of, meta, t, st |
| `crates/fx-core/src/sys/windows.rs` | units, ticks, info, metadata, system_time, ... |
| `crates/fx-core/src/walk.rs` | dirs, others, symlinks, count, kind, ... |
| `crates/fx-core/tests/oracle.rs` | Row |
| `crates/fx-core/tests/search.rs` | keep, dir, kind_of, ft, root, ... |
| `crates/fx-gui/src/views/search/results.rs` | kind_label, hit |
| `crates/fx-gui/src/views/table.rs` | column, sort_column |
| `crates/fx-remote/src/ftp/listing.rs` | meta_of, file, file, kind_of |
| `crates/fx-remote/src/gdrive/listing.rs` | items, build_listing |
| `crates/fx-remote/src/sftp/listing.rs` | mode_of, push_entry, metadata, dir, modified_of, ... |
| `crates/fx-remote/src/sftp/ops.rs` | path, sftp, stat |

## Connected Communities

- **src/explorer +30 dirs** (15 cross-edges)
- **src/devices +10 dirs** (7 cross-edges)
- **fx-app/src +6 dirs · then** (4 cross-edges)
- **copy/pipeline +36 dirs** (4 cross-edges)
- **src/properties +2 dirs** (3 cross-edges)
- **src/archive · header** (2 cross-edges)
- **src/sys +6 dirs** (2 cross-edges)
- **src/meta · add_mac** (1 cross-edges)
- **src/meta +2 dirs · fail** (1 cross-edges)
- **src/meta +35 dirs** (1 cross-edges)
- **src/archive · options** (1 cross-edges)
- **src/gdrive · file** (1 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **src/properties +13 dirs** (1 cross-edges)
- **fx-core/src · FsKind** (1 cross-edges)
- **src/sftp +17 dirs** (1 cross-edges)
- **fx-core/src +5 dirs** (1 cross-edges)
- **src/archive · from_civil** (1 cross-edges)
- **src/bulk_rename · plan_with** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **fx-app/src · extension** (1 cross-edges)
- **src/meta +5 dirs** (1 cross-edges)
- **src/meta · Space** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-174")
explore(operation:"context", task:"understand src/sys +16 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
