---
name: gortex-src-s3-15-dirs
description: "Work in the src/s3 +15 dirs area — 540 symbols across 44 files (74% cohesion)"
---

# src/s3 +15 dirs

540 symbols | 44 files | 74% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/restore.rs`
- `crates/fx-app/src/servers/draft.rs`
- `crates/fx-app/src/servers/draft_tests.rs`
- `crates/fx-app/src/servers/fixtures.rs`
- `crates/fx-cli/src/remote.rs`
- `crates/fx-core/src/fs/error.rs`
- `crates/fx-core/src/fs/mod.rs`
- `crates/fx-core/src/remote_path.rs`
- `crates/fx-core/src/remote_path/tests.rs`
- `crates/fx-core/src/sys/unix_copy.rs`
- `crates/fx-core/src/sys/unix_copy/linux_tests.rs`
- `crates/fx-core/tests/local_fs.rs`
- `crates/fx-gui/src/views/connect/widgets.rs`
- `crates/fx-remote/src/ftp/connect.rs`
- `crates/fx-remote/src/ftp/gate.rs`
- `crates/fx-remote/src/ftp/listing.rs`
- `crates/fx-remote/src/ftp/mod.rs`
- `crates/fx-remote/src/ftp/ops.rs`
- `crates/fx-remote/src/ftp/paths.rs`
- `crates/fx-remote/src/ftp/read.rs`
- `crates/fx-remote/src/ftp/write.rs`
- `crates/fx-remote/src/gdrive/mod.rs`
- `crates/fx-remote/src/gdrive/model.rs`
- `crates/fx-remote/src/gdrive/ops.rs`
- `crates/fx-remote/src/paste.rs`
- `crates/fx-remote/src/profile.rs`
- `crates/fx-remote/src/s3/connect.rs`
- `crates/fx-remote/src/s3/copy.rs`
- `crates/fx-remote/src/s3/errors.rs`
- `crates/fx-remote/src/s3/keys.rs`
- `crates/fx-remote/src/s3/listing.rs`
- `crates/fx-remote/src/s3/mod.rs`
- `crates/fx-remote/src/s3/ops.rs`
- `crates/fx-remote/src/s3/read.rs`
- `crates/fx-remote/src/s3/session.rs`
- `crates/fx-remote/src/s3/write.rs`
- `crates/fx-remote/src/sftp/fs.rs`
- `crates/fx-remote/src/sftp/ops.rs`
- `crates/fx-remote/src/webdav/connect.rs`
- `crates/fx-remote/src/webdav/listing.rs`
- `crates/fx-remote/src/webdav/mod.rs`
- `crates/fx-remote/src/webdav/ops.rs`
- `crates/fx-remote/src/webdav/write.rs`
- `crates/fx-remote/src/webdav/xml.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/restore.rs` | w, replacement, redirect, index |
| `crates/fx-app/src/servers/draft.rs` | draft, folder_text, path, folder, from_server_draft |
| `crates/fx-app/src/servers/draft_tests.rs` | a_home_relative_folder_is_shown_with_its_tilde |
| `crates/fx-app/src/servers/fixtures.rs` | open_read, range, path, rename, to, ... |
| `crates/fx-cli/src/remote.rs` | create_new, mkdir, stat, rename, 0, ... |
| `crates/fx-core/src/fs/error.rs` | FsResult, T |
| `crates/fx-core/src/fs/mod.rs` | Stat, server_move, _from, commit, kind, ... |
| `crates/fx-core/src/remote_path.rs` | deserializer, root, RemotePath, parent, is_root, ... |
| `crates/fx-core/src/remote_path/tests.rs` | empty_and_control_characters_are_refused, child_keeps_a_backslash_name, url_path_escapes_percent_backslash_and_control_names, join_ignores_a_leading_slash_and_stays_under_self, root_has_no_parent_or_file_name, ... |
| `crates/fx-core/src/sys/unix_copy.rs` | raise_fd_limit |
| `crates/fx-core/src/sys/unix_copy/linux_tests.rs` | the_open_file_limit_is_raised_to_the_hard_limit |
| `crates/fx-core/tests/local_fs.rs` | server_side_operations_are_unsupported_locally |
| `crates/fx-gui/src/views/connect/widgets.rs` | submit_flag, ctx, take_submit |
| `crates/fx-remote/src/ftp/connect.rs` | port, address, tuned, password, open, ... |
| `crates/fx-remote/src/ftp/gate.rs` | discard, R, track, result |
| `crates/fx-remote/src/ftp/listing.rs` | lines, dir, text, mlsd_lists_files_and_folders_without_dot_entries, to_listing, ... |
| `crates/fx-remote/src/ftp/mod.rs` | with_session, open_read, _from, ranged_read, _len_hint, ... |
| `crates/fx-remote/src/ftp/ops.rs` | from, folder, remove_files_in, make_dir, path, ... |
| `crates/fx-remote/src/ftp/paths.rs` | root, resolve_base, server_paths_hang_below_the_base, text, server_path, ... |
| `crates/fx-remote/src/ftp/read.rs` | buf, path, wanted, count, read, ... |
| `crates/fx-remote/src/ftp/write.rs` | unique_nonce, no_rename, commit, target, FtpWriter, ... |
| `crates/fx-remote/src/gdrive/mod.rs` | create_new, _len_hint, path |
| `crates/fx-remote/src/gdrive/model.rs` | drive_scope, path, copies_and_moves_stay_within_one_drive, path, text |
| `crates/fx-remote/src/gdrive/ops.rs` | item, ensure_movable, from, to |
| `crates/fx-remote/src/paste.rs` | path, folder |
| `crates/fx-remote/src/profile.rs` | minimal_documents_get_defaults |
| `crates/fx-remote/src/s3/connect.rs` | open, client, rt, profile, secrets |
| `crates/fx-remote/src/s3/copy.rs` | objects, from_prefix, from_key, done, delete_source, ... |
| `crates/fx-remote/src/s3/errors.rs` | body, status_label, unknown_codes_fall_back_to_the_status, code, status, ... |
| `crates/fx-remote/src/s3/keys.rs` | path, path, prefix, prefixes_are_trimmed_and_end_with_one_slash, root, ... |
| `crates/fx-remote/src/s3/listing.rs` | path, ObjectInfo, parent, kind, path, ... |
| `crates/fx-remote/src/s3/mod.rs` | mode, server_copy, mkdir, create_new, to, ... |
| `crates/fx-remote/src/s3/ops.rs` | total, answer, remove_tree, delete_keys, path, ... |
| `crates/fx-remote/src/s3/read.rs` | range, get, session, range_headers, range_header, ... |
| `crates/fx-remote/src/s3/session.rs` | root, request, send_unchecked, send_text, creds, ... |
| `crates/fx-remote/src/s3/write.rs` | too_large, body, path, len_hint, put_new, ... |
| `crates/fx-remote/src/sftp/fs.rs` | mode, path, sftp, remove, set_permissions, ... |
| `crates/fx-remote/src/sftp/ops.rs` | remove, fs, root, sftp, sftp, ... |
| `crates/fx-remote/src/webdav/connect.rs` | build_client |
| `crates/fx-remote/src/webdav/listing.rs` | push_entry, build_listing, path, path, stat_of, ... |
| `crates/fx-remote/src/webdav/mod.rs` | keep_alive, path, stat, path, create_new, ... |
| `crates/fx-remote/src/webdav/ops.rs` | session, condition, refuse_if, guard_kind, path, ... |
| `crates/fx-remote/src/webdav/write.rs` | session, create_new, exists, path, path, ... |
| `crates/fx-remote/src/webdav/xml.rs` | href, Resource, modified, size, is_dir |

## Connected Communities

- **src/explorer +30 dirs** (16 cross-edges)
- **fx-remote/src · block_on** (10 cross-edges)
- **src/sys +16 dirs** (9 cross-edges)
- **src/sftp +17 dirs** (9 cross-edges)
- **fx-core · as_str** (5 cross-edges)
- **src/webdav · send** (5 cross-edges)
- **src/ftp · acquire** (5 cross-edges)
- **src/explorer +13 dirs** (4 cross-edges)
- **fx-core/src · path** (3 cross-edges)
- **fx-app/src +6 dirs · find** (3 cross-edges)
- **src/devices +10 dirs** (3 cross-edges)
- **src/webdav · path_of** (2 cross-edges)
- **src/meta +5 dirs** (2 cross-edges)
- **src/servers +2 dirs · ServerConfig** (2 cross-edges)
- **src/explorer +3 dirs · build** (2 cross-edges)
- **src/copy +2 dirs · copy** (1 cross-edges)
- **src/ftp · Features** (1 cross-edges)
- **src/meta +2 dirs · bytes** (1 cross-edges)
- **tests/http_stubs · start · s3** (1 cross-edges)
- **src/properties +13 dirs** (1 cross-edges)
- **views/connect +5 dirs** (1 cross-edges)
- **src/servers · DraftError** (1 cross-edges)
- **src/gdrive · rename** (1 cross-edges)
- **src/copy +4 dirs** (1 cross-edges)
- **src/s3 · credentials** (1 cross-edges)
- **meta/winapply +1 dirs** (1 cross-edges)
- **src/ftp · from_profile** (1 cross-edges)
- **src/ftp · parse_line** (1 cross-edges)
- **src/properties +2 dirs** (1 cross-edges)
- **src/sftp · create_new** (1 cross-edges)
- **views/connect +2 dirs** (1 cross-edges)
- **fx-core/src +2 dirs · LocationError** (1 cross-edges)
- **views/search +9 dirs** (1 cross-edges)
- **fx-app/src +2 dirs · buttons** (1 cross-edges)
- **src/gdrive · block** (1 cross-edges)
- **src/s3 · build_listing** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-393")
explore(operation:"context", task:"understand src/s3 +15 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
