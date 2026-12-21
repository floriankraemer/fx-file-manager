---
name: gortex-fx-core-endpoint
description: "Work in the fx-core · Endpoint area — 191 symbols across 10 files (72% cohesion)"
---

# fx-core · Endpoint

191 symbols | 10 files | 72% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-core/src/copy/remote/endpoint.rs`
- `crates/fx-core/src/copy/remote/endpoint/tests.rs`
- `crates/fx-core/src/copy/remote/file.rs`
- `crates/fx-core/src/copy/remote/mod.rs`
- `crates/fx-core/src/copy/remote/place.rs`
- `crates/fx-core/src/copy/remote/tree.rs`
- `crates/fx-core/src/copy/remote/workers.rs`
- `crates/fx-core/src/sys/std_fs.rs`
- `crates/fx-core/src/sys/unix_copy.rs`
- `crates/fx-core/tests/local_fs.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-core/src/copy/remote/endpoint.rs` | max_streams, fs, other, child, Endpoint, ... |
| `crates/fx-core/src/copy/remote/endpoint/tests.rs` | same_server_needs_a_server_and_equal_ids, same_entry_compares_server_and_path, url, remote, sibling_replaces_the_last_component_and_a_root_has_none, ... |
| `crates/fx-core/src/copy/remote/file.rs` | Copied, copied_by_server, Done, job, job, ... |
| `crates/fx-core/src/copy/remote/mod.rs` | sized, req, dst, item, workers, ... |
| `crates/fx-core/src/copy/remote/place.rs` | src, staging, src, len, meta_of, ... |
| `crates/fx-core/src/copy/remote/tree.rs` | i, src, src, src, tx, ... |
| `crates/fx-core/src/copy/remote/workers.rs` | items, requested, items, peak_streams_per_worker, worker_count |
| `crates/fx-core/src/sys/std_fs.rs` | hidden_and_inode, md, _name, _entry |
| `crates/fx-core/src/sys/unix_copy.rs` | free_space, path |
| `crates/fx-core/tests/local_fs.rs` | create_new_never_replaces |

## Connected Communities

- **copy/pipeline +36 dirs** (14 cross-edges)
- **src/explorer +30 dirs** (8 cross-edges)
- **src/sftp +17 dirs** (8 cross-edges)
- **src/copy +2 dirs · Shared** (6 cross-edges)
- **fx-core · error_count** (2 cross-edges)
- **src/copy +4 dirs** (1 cross-edges)
- **src/copy · times_round_trip_through_system…** (1 cross-edges)
- **fx-core · as_str** (1 cross-edges)
- **src/copy · selection_matrix** (1 cross-edges)
- **src/sys +6 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-154")
explore(operation:"context", task:"understand fx-core · Endpoint", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
