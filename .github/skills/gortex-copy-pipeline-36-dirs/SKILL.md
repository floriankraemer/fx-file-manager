---
name: gortex-copy-pipeline-36-dirs
description: "Work in the copy/pipeline +36 dirs area — 1617 symbols across 112 files (80% cohesion)"
---

# copy/pipeline +36 dirs

1617 symbols | 112 files | 80% cohesion

## When to Use

Use this skill when working on files in:
- `Makefile`
- `crates/fx-app/src/bulk_rename/mod.rs`
- `crates/fx-app/src/bulk_rename/plan.rs`
- `crates/fx-app/src/bulk_rename/scope.rs`
- `crates/fx-app/src/bulk_rename/template.rs`
- `crates/fx-app/src/clipboard.rs`
- `crates/fx-app/src/explorer/archive.rs`
- `crates/fx-app/src/explorer/archive_tests.rs`
- `crates/fx-app/src/explorer/chooser.rs`
- `crates/fx-app/src/explorer/opener.rs`
- `crates/fx-app/src/instance/mod.rs`
- `crates/fx-app/src/instance/protocol.rs`
- `crates/fx-app/src/instance/unix.rs`
- `crates/fx-app/src/instance/windows.rs`
- `crates/fx-app/src/ops.rs`
- `crates/fx-app/src/probe.rs`
- `crates/fx-app/src/properties/apply.rs`
- `crates/fx-app/src/properties/native.rs`
- `crates/fx-app/src/properties/subject.rs`
- `crates/fx-app/src/properties/tests/sharing.rs`
- `crates/fx-app/src/remote_ops.rs`
- `crates/fx-app/src/servers/terminal.rs`
- `crates/fx-app/src/settings/mod.rs`
- `crates/fx-app/src/settings/paths.rs`
- `crates/fx-app/src/temp.rs`
- `crates/fx-app/src/thumbnails.rs`
- `crates/fx-cli/src/find.rs`
- `crates/fx-cli/src/main.rs`
- `crates/fx-core/src/archive/create.rs`
- `crates/fx-core/src/archive/create_walk.rs`
- `crates/fx-core/src/archive/create_writers.rs`
- `crates/fx-core/src/archive/destination.rs`
- `crates/fx-core/src/archive/extract.rs`
- `crates/fx-core/src/archive/index.rs`
- `crates/fx-core/src/archive/meter.rs`
- `crates/fx-core/src/archive/names.rs`
- `crates/fx-core/src/archive/origin.rs`
- `crates/fx-core/src/archive/source.rs`
- `crates/fx-core/src/archive/tar_stream.rs`
- `crates/fx-core/src/copy/mod.rs`
- `crates/fx-core/src/copy/pipeline/backend.rs`
- `crates/fx-core/src/copy/pipeline/conflicts.rs`
- `crates/fx-core/src/copy/pipeline/dirs.rs`
- `crates/fx-core/src/copy/pipeline/entry.rs`
- `crates/fx-core/src/copy/pipeline/errors.rs`
- `crates/fx-core/src/copy/pipeline/links.rs`
- `crates/fx-core/src/copy/pipeline/mod.rs`
- `crates/fx-core/src/copy/pipeline/moves.rs`
- `crates/fx-core/src/copy/pipeline/preflight.rs`
- `crates/fx-core/src/copy/pipeline/streaming.rs`
- `crates/fx-core/src/copy/pipeline/tests.rs`
- `crates/fx-core/src/copy/pipeline/two_phase.rs`
- `crates/fx-core/src/copy/plan.rs`
- `crates/fx-core/src/copy/progress.rs`
- `crates/fx-core/src/copy/remote/file.rs`
- `crates/fx-core/src/copy/remote/tree.rs`
- `crates/fx-core/src/copy/verify.rs`
- `crates/fx-core/src/devices/mod.rs`
- `crates/fx-core/src/devices/smb.rs`
- `crates/fx-core/src/fs/error.rs`
- `crates/fx-core/src/fs/local.rs`
- `crates/fx-core/src/location.rs`
- `crates/fx-core/src/location_error.rs`
- `crates/fx-core/src/meta/change.rs`
- `crates/fx-core/src/meta/macmeta.rs`
- `crates/fx-core/src/meta/macmeta/tests.rs`
- `crates/fx-core/src/meta/mod.rs`
- `crates/fx-core/src/meta/share/mod.rs`
- `crates/fx-core/src/meta/share/native.rs`
- `crates/fx-core/src/meta/share/native/tests.rs`
- `crates/fx-core/src/meta/share/samba.rs`
- `crates/fx-core/src/meta/share/samba/tests.rs`
- `crates/fx-core/src/meta/tests.rs`
- `crates/fx-core/src/meta/winapply/tests.rs`
- `crates/fx-core/src/meta/windows/file.rs`
- `crates/fx-core/src/meta/windows/mod.rs`
- `crates/fx-core/src/meta/windows/security.rs`
- `crates/fx-core/src/meta/windows/tests.rs`
- `crates/fx-core/src/meta/windows/version.rs`
- `crates/fx-core/src/programs.rs`
- `crates/fx-core/src/remote_path.rs`
- `crates/fx-core/src/storage.rs`
- `crates/fx-core/src/sys/cloud_pin.rs`
- `crates/fx-core/src/sys/linux.rs`
- `crates/fx-core/src/sys/macos.rs`
- `crates/fx-core/src/sys/std_copy.rs`
- `crates/fx-core/src/sys/unix_copy.rs`
- `crates/fx-core/src/sys/unix_copy/experimental.rs`
- `crates/fx-core/src/sys/unix_copy/linux_tests.rs`
- `crates/fx-core/src/sys/windows.rs`
- `crates/fx-core/src/sys/windows_copy.rs`
- `crates/fx-core/src/volume.rs`
- `crates/fx-core/src/walk.rs`
- `crates/fx-core/src/watch.rs`
- `crates/fx-core/tests/copy.rs`
- `crates/fx-core/tests/remote_copy.rs`
- `crates/fx-gui/src/clipboard/macos.rs`
- `crates/fx-gui/src/clipboard/x11.rs`
- `crates/fx-gui/src/views/tab_drag.rs`
- `crates/fx-gui/src/views/xdnd.rs`
- `crates/fx-remote/src/ftp/write.rs`
- `crates/fx-remote/src/gdrive/write.rs`
- `crates/fx-remote/src/s3/read.rs`
- `crates/fx-remote/src/s3/write.rs`
- `crates/fx-remote/src/secrets.rs`
- `crates/fx-remote/src/sftp/process.rs`
- `crates/fx-remote/src/sftp/write.rs`
- `crates/fx-remote/src/webdav/write.rs`
- `crates/fx-thumbs/src/decode.rs`
- `crates/fx-thumbs/src/freedesktop.rs`
- `crates/fx-thumbs/src/tumbler.rs`
- `crates/icon-theme/src/lib.rs`

## Key Files

| File | Symbols |
|------|---------|
| `Makefile` | debug |
| `crates/fx-app/src/bulk_rename/mod.rs` | modified, created, Meta, artist, year, ... |
| `crates/fx-app/src/bulk_rename/plan.rs` | f, fmt |
| `crates/fx-app/src/bulk_rename/scope.rs` | unreadable, _err, _dir |
| `crates/fx-app/src/bulk_rename/template.rs` | fmt, f, fmt, f |
| `crates/fx-app/src/clipboard.rs` | files, share, published, Copied, set, ... |
| `crates/fx-app/src/explorer/archive.rs` | SystemOpen |
| `crates/fx-app/src/explorer/archive_tests.rs` | path, record_open |
| `crates/fx-app/src/explorer/chooser.rs` | path, ask_portal, choose_and_open, _on_unavailable, choose_and_open, ... |
| `crates/fx-app/src/explorer/opener.rs` | path, open_with_system |
| `crates/fx-app/src/instance/mod.rs` | folder, deadline, send, address |
| `crates/fx-app/src/instance/protocol.rs` | a_folder_that_is_not_utf8_survives_the_wire, input, write_request, no_folder_stays_none, only_the_acknowledge_byte_acknowledges, ... |
| `crates/fx-app/src/instance/unix.rs` | address, Stream, connect |
| `crates/fx-app/src/instance/windows.rs` | address, bind, connect_client, Stream, connect, ... |
| `crates/fx-app/src/ops.rs` | unlink_symlink, path |
| `crates/fx-app/src/probe.rs` | check, T, subject, timed, what |
| `crates/fx-app/src/properties/apply.rs` | _program, run, args |
| `crates/fx-app/src/properties/native.rs` | title, _title, show_page, path, show_page, ... |
| `crates/fx-app/src/properties/subject.rs` | is_dir |
| `crates/fx-app/src/properties/tests/sharing.rs` | program, run, _program, run, _args, ... |
| `crates/fx-app/src/remote_ops.rs` | make_dir, path, fs, io_error, e |
| `crates/fx-app/src/servers/terminal.rs` | launch_terminal, ssh_command, current |
| `crates/fx-app/src/settings/mod.rs` | d, D, theme_id |
| `crates/fx-app/src/settings/paths.rs` | tmp, text, write_synced, path, sync_parent_dir, ... |
| `crates/fx-app/src/temp.rs` | root, private_dir_in, private_temp_dir, private_builder |
| `crates/fx-app/src/thumbnails.rs` | queue, ready, Shared |
| `crates/fx-cli/src/find.rs` | finish |
| `crates/fx-cli/src/main.rs` | e, is_broken_pipe |
| `crates/fx-core/src/archive/create.rs` | read, Tracked, request, temp, req, ... |
| `crates/fx-core/src/archive/create_walk.rs` | path, name, meta, path, name, ... |
| `crates/fx-core/src/archive/create_writers.rs` | entry, dir, file, ArchiveWriter, content, ... |
| `crates/fx-core/src/archive/destination.rs` | T, attributes, apply_to_dir, rel, keep, ... |
| `crates/fx-core/src/archive/extract.rs` | result, max, total, CancelAfterFirstChunk, dest, ... |
| `crates/fx-core/src/archive/index.rs` | limits, limits, cached, inner, Index, ... |
| `crates/fx-core/src/archive/meter.rs` | compressed, count, shared, Trip, 0, ... |
| `crates/fx-core/src/archive/names.rs` | depth, check_part, part |
| `crates/fx-core/src/archive/origin.rs` | mark, 0, of, path, Origin, ... |
| `crates/fx-core/src/archive/source.rs` | format, invalid, mode, open_zip, path, ... |
| `crates/fx-core/src/archive/tar_stream.rs` | left, inner, limits, is_metadata, consume, ... |
| `crates/fx-core/src/copy/mod.rs` | op, e, items, default, not_started |
| `crates/fx-core/src/copy/pipeline/backend.rs` | at, at, FileCtx, plan, pair, ... |
| `crates/fx-core/src/copy/pipeline/conflicts.rs` | e, src_meta, dst_name, dst_name, T, ... |
| `crates/fx-core/src/copy/pipeline/dirs.rs` | name, dst, open_dir_pair, item, open, ... |
| `crates/fx-core/src/copy/pipeline/entry.rs` | cloned, e, counted, path, target, ... |
| `crates/fx-core/src/copy/pipeline/errors.rs` | op, e, is_file_errno, _e, at, ... |
| `crates/fx-core/src/copy/pipeline/links.rs` | Existing, sh, Leader, 0, Done, ... |
| `crates/fx-core/src/copy/pipeline/mod.rs` | op, policy, plan, path, renamed, ... |
| `crates/fx-core/src/copy/pipeline/moves.rs` | dst, item, rename_onto_existing, item, src, ... |
| `crates/fx-core/src/copy/pipeline/preflight.rs` | meta, is_inside, real_src, known_bytes, kind, ... |
| `crates/fx-core/src/copy/pipeline/streaming.rs` | count_unsized, files |
| `crates/fx-core/src/copy/pipeline/tests.rs` | only_a_copying_move_off_linux_syncs_each_file, a_folder_is_inside_itself_by_path_or_by_identity, only_a_known_inode_on_the_same_device_is_the_same_file, a_cancel_ends_a_merge, only_dense_files_have_a_size_known_before_the_walk |
| `crates/fx-core/src/copy/pipeline/two_phase.rs` | fds, name, keep_both, order, progress, ... |
| `crates/fx-core/src/copy/plan.rs` | clones |
| `crates/fx-core/src/copy/progress.rs` | Link, f, fmt, path, plain, ... |
| `crates/fx-core/src/copy/remote/file.rs` | job, writer, bytes, count, pump, ... |
| `crates/fx-core/src/copy/remote/tree.rs` | i, item, moved_in_place |
| `crates/fx-core/src/copy/verify.rs` | digest, path, sh |
| `crates/fx-core/src/devices/mod.rs` | fmt, f |
| `crates/fx-core/src/devices/smb.rs` | fmt, f |
| `crates/fx-core/src/fs/error.rs` | source, f, fmt, e, from |
| `crates/fx-core/src/fs/local.rs` | buf, write |
| `crates/fx-core/src/location.rs` | f, f, Err, fmt, fmt, ... |
| `crates/fx-core/src/location_error.rs` | f, fmt |
| `crates/fx-core/src/meta/change.rs` | f, TooDeep, fmt |
| `crates/fx-core/src/meta/macmeta.rs` | path, flags, set_flags, path, flags |
| `crates/fx-core/src/meta/macmeta/tests.rs` | set_flags, path, flags |
| `crates/fx-core/src/meta/mod.rs` | remove_quarantine, path, name, lookup_account |
| `crates/fx-core/src/meta/share/mod.rs` | program, run, args, _args, run, ... |
| `crates/fx-core/src/meta/share/native.rs` | output, read_windows, runner, checked, path |
| `crates/fx-core/src/meta/share/native/tests.rs` | _args, program, run |
| `crates/fx-core/src/meta/share/samba.rs` | 0, Problem, Io, 0, Error, ... |
| `crates/fx-core/src/meta/share/samba/tests.rs` | run, _args, program, _program, args, ... |
| `crates/fx-core/src/meta/tests.rs` | an_account_name_must_be_usable_before_it_is_looked_up |
| `crates/fx-core/src/meta/winapply/tests.rs` | folder, pin |
| `crates/fx-core/src/meta/windows/file.rs` | path, path, volume, stream, path, ... |
| `crates/fx-core/src/meta/windows/mod.rs` | ok, path, real_attributes, narrow, access, ... |
| `crates/fx-core/src/meta/windows/security.rs` | dacl, path, name, set_dacl, lookup_account, ... |
| `crates/fx-core/src/meta/windows/tests.rs` | unknown_names_are_not_accounts |
| `crates/fx-core/src/meta/windows/version.rs` | has_resource, path |
| `crates/fx-core/src/programs.rs` | a_tool_is_searched_on_the_path_where_there_is_no_common_place, system_program, system_directory, name |
| `crates/fx-core/src/remote_path.rs` | fmt, f |
| `crates/fx-core/src/storage.rs` | f, fmt |
| `crates/fx-core/src/sys/cloud_pin.rs` | pin, _path, set_pin, path, set_pin, ... |
| `crates/fx-core/src/sys/linux.rs` | push, name |
| `crates/fx-core/src/sys/macos.rs` | Fd, enumerate, metadata, buf, f, ... |
| `crates/fx-core/src/sys/std_copy.rs` | meter, name, m, probe_file, name, ... |
| `crates/fx-core/src/sys/unix_copy.rs` | copy_special, dst_name, dst, warnings, out, ... |
| `crates/fx-core/src/sys/unix_copy/experimental.rs` | ranges, ctx, meter, range, range_worker, ... |
| `crates/fx-core/src/sys/unix_copy/linux_tests.rs` | path, xattrs_that_cannot_be_listed_or_written_are_warnings, a_copied_fifo_keeps_its_permissions, fifo, long_xattr_lists_and_large_values_are_copied_whole, ... |
| `crates/fx-core/src/sys/windows.rs` | path, read_blocks, out, out, f, ... |
| `crates/fx-core/src/sys/windows_copy.rs` | meter, name, note_identity_failure, meter, f, ... |
| `crates/fx-core/src/volume.rs` | f, fmt |
| `crates/fx-core/src/walk.rs` | dir, unreadable, _dir, unreadable, _err, ... |
| `crates/fx-core/src/watch.rs` | event, changed, report |
| `crates/fx-core/tests/copy.rs` | rustix_mkfifo, p |
| `crates/fx-core/tests/remote_copy.rs` | flush, buf, read |
| `crates/fx-gui/src/clipboard/macos.rs` | write, files |
| `crates/fx-gui/src/clipboard/x11.rs` | write, files |
| `crates/fx-gui/src/views/tab_drag.rs` | viewport, window, strip, Placed, content |
| `crates/fx-gui/src/views/xdnd.rs` | Result, T |
| `crates/fx-remote/src/ftp/write.rs` | flush |
| `crates/fx-remote/src/gdrive/write.rs` | file, flush, start, end, read_chunk |
| `crates/fx-remote/src/s3/read.rs` | read, out |
| `crates/fx-remote/src/s3/write.rs` | SpoolWriter, len, flush, commit, file, ... |
| `crates/fx-remote/src/secrets.rs` | 0, e, fmt, f, f, ... |
| `crates/fx-remote/src/sftp/process.rs` | a_missing_ssh_binary_is_explained, spawn_error, error |
| `crates/fx-remote/src/sftp/write.rs` | error, flush, broken |
| `crates/fx-remote/src/webdav/write.rs` | spool, SpoolWriter, write, url, session, ... |
| `crates/fx-thumbs/src/decode.rs` | decode_any, path |
| `crates/fx-thumbs/src/freedesktop.rs` | thumb, uri, path, stamp, stamp, ... |
| `crates/fx-thumbs/src/tumbler.rs` | wait, uri, mime, handle, flavor, ... |
| `crates/icon-theme/src/lib.rs` | f, fmt |

## Entry Points

- `crates/fx-core/src/archive/destination.rs::existing_names_are_kept_and_discard_leaves_them`

## Connected Communities

- **src/explorer +30 dirs** (41 cross-edges)
- **src/sftp +17 dirs** (15 cross-edges)
- **src/copy +2 dirs · Shared** (14 cross-edges)
- **src/sys +16 dirs** (10 cross-edges)
- **fx-core · Endpoint** (9 cross-edges)
- **meta/windows +7 dirs** (9 cross-edges)
- **src/devices +10 dirs** (7 cross-edges)
- **src/explorer +4 dirs** (6 cross-edges)
- **src/copy +4 dirs** (5 cross-edges)
- **src/explorer +13 dirs** (5 cross-edges)
- **src/bulk_rename +7 dirs** (5 cross-edges)
- **src/properties +13 dirs** (5 cross-edges)
- **src/s3 +15 dirs** (5 cross-edges)
- **fx-app/src +6 dirs · then** (4 cross-edges)
- **src/copy · selection_matrix** (4 cross-edges)
- **src/archive · Format** (4 cross-edges)
- **src/archive · entry** (3 cross-edges)
- **copy/pipeline · error_classes** (3 cross-edges)
- **fx-thumbs/src · ThumbError** (2 cross-edges)
- **src/sys +1 dirs** (2 cross-edges)
- **src/meta +5 dirs** (2 cross-edges)
- **src/properties +2 dirs** (2 cross-edges)
- **src/explorer +3 dirs · build** (2 cross-edges)
- **src/sys · system_time** (2 cross-edges)
- **src/archive · header** (2 cross-edges)
- **fx-core/src · plan** (2 cross-edges)
- **src/copy · times_round_trip_through_system…** (2 cross-edges)
- **src/sys · parse_record** (2 cross-edges)
- **fx-core/src · path** (2 cross-edges)
- **copy/pipeline · write** (1 cross-edges)
- **meta/windows · read** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **copy/pipeline · copy_in_order** (1 cross-edges)
- **fx-app/src · write** (1 cross-edges)
- **src/archive · is_windows_name** (1 cross-edges)
- **src/archive · read · origin (4)** (1 cross-edges)
- **src/archive +4 dirs** (1 cross-edges)
- **src/servers · terminal_launch** (1 cross-edges)
- **tests/http_stubs · last** (1 cross-edges)
- **src/archive · from_civil** (1 cross-edges)
- **src/copy · resolve** (1 cross-edges)
- **fx-app/src · FileClipboard** (1 cross-edges)
- **src/archive · is_selected** (1 cross-edges)
- **fx-remote/src · block_on** (1 cross-edges)
- **tests/http_stubs · start · s3** (1 cross-edges)
- **src/archive +5 dirs** (1 cross-edges)
- **src/clipboard · formats** (1 cross-edges)
- **fx-thumbs/src · take** (1 cross-edges)
- **src/explorer +5 dirs** (1 cross-edges)
- **fx-app/src +6 dirs · find** (1 cross-edges)
- **fx-cli/src +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-361")
explore(operation:"context", task:"understand copy/pipeline +36 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/fx-core/src/archive/destination.rs::existing_names_are_kept_and_discard_leaves_them"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
