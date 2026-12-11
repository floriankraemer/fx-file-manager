# Memory optimizations

This is the record of a memory-focused code review from 2026-11-28 and of what has been done about it.
Every saving is an estimate from reading the code.
No heap or RSS was measured, so measure before and after when you pick up an open item.
Savings overlap and must not be added up.

## Applied

Applied in pull request #75.

| ID | Optimization | Where | Estimated saving |
|---|---|---|---|
| M02 | The transfer error report lays out only its visible rows and builds the copy text only on demand. | `fx-gui` `views/transfers.rs` | 200 MB or more at 10,000 errors with the report open (least certain number) |
| M03 | The thumbnail texture budget is 96 MiB instead of 256 MiB, and the textures are released when no window shows the Icons view. | `fx-gui` `views/thumbs.rs` | 160 to 190 MB |
| M06 | The summary, the transfer handle and the view model share one error report. | `fx-core` `copy/progress.rs`, `fx-app` `transfers.rs` | 40 MB or more per 100,000 errors, plus allocation churn |
| M11 | Rasterised icons are no longer cached on the CPU, and textures of unused sizes are freed. | `icon-theme` `render.rs`, `fx-gui` `views/icons.rs` | 10 MB typical, up to 80 MB after zooming |
| M14 | Queued and finished thumbnails are dropped when no window shows the Icons view. | `fx-app` `thumbnails.rs` | Up to 57 MB |
| M16 | A search batch no longer reserves one hit slot per folder entry on its first hit. | `fx-search` `engines/walk.rs` | 3.2 MB per matching 100,000-entry folder in flight |
| M17 | A finished directory listing is shrunk to its size. | `fx-core` `list.rs` | About 2 MB per 100,000 entries |

Behaviour changes that came with these:

- Returning to the Icons view reloads the thumbnails.
  The same happens after anything else that hides the grid, such as the search results or a loading folder.
- Long lines in the transfer error report are elided and shown in full on hover.

## Open

Risk is the chance and cost of breaking behaviour, performance or platform support.

| ID | Optimization | Where | Estimated saving | Risk |
|---|---|---|---|---|
| M01 | Resize in the native pixel type before rotating and converting to RGBA, and allow only one large decode at a time. | `fx-thumbs` `decode.rs`, `fx-app` `thumbnails.rs` | Worst case from about 3 GB to 0.3 GB, about 120 MB per worker at 24 MP | Medium |
| M04 | Use a leaner renderer: either `glow` on Linux and Windows, or `wgpu` with `MemoryUsage` hints, low power preference and low latency. | `fx-gui` `Cargo.toml`, `main.rs` | `glow` 50 to 150 MB, tuned `wgpu` 20 to 100 MB (low confidence) | High for `glow`, low to medium for tuning |
| M05 | Unload large inactive tabs and reload them on activation. | `fx-app` `tab.rs`, `explorer/watch.rs` | About 100 MB for 10 tabs of 100,000 files | Medium to high |
| M07 | Store an index into the request per selected item, and the copy plan once per group. | `fx-core` `copy/pipeline/preflight.rs` | About 40 MB per 100,000 selected items | Medium |
| M08 | Give the preload cache a total entry budget per window, not only a limit per folder. | `fx-app` `explorer/preload.rs` | 20 to 30 MB per window | Low |
| M09 | Use compact per-file records with a name arena in the two-phase (HDD) copy, and do not repeat destination folder paths. | `fx-core` `copy/pipeline/two_phase.rs` | About 11 MB per 100,000 files | Medium |
| M10 | Return freed image buffers to the system on glibc with `malloc_trim` or arena settings. | Linux only | 10 to 50 MB (low confidence) | Low to medium |
| M12 | Pack `Entry` from 72 to 40 bytes. | `fx-core` `listing.rs` and all users | 3.2 MB per 100,000 entries and listing copy | Medium to high |
| M13 | Reduce the HDD read-ahead batch from 64 MiB to 32 MiB. | `fx-core` `copy/pipeline/two_phase.rs` | 32 MB peak per same-disk HDD copy | Medium until benchmarked |
| M15 | Replace the CJK and custom font heap copies with egui's memory-mapped system font fallback. | `fx-gui` `theme.rs` | 4 to 20 MB, only with Chinese or a custom font | Medium |
| M18 | Write `stat` results straight into the entries instead of through temporary buffers. | `fx-core` `sys/linux.rs` | 7 to 10 MB peak per 100,000 entries | Low to medium |
| M19 | Keep the selection as rows or indices instead of copied names. | `fx-app` `tab.rs` | About 8 MB per 100,000 selected | Medium to high |
| M20 | Share the parent folder path between search hits. | `fx-search` `engines/walk.rs` | About 6 MB per 100,000 hits | Medium |
| M21 | Limit the font atlas to 2048 pixels through `max_texture_side`. | `fx-gui` | 2 to 16 MB, more with `glow` | Low to medium |
| M22 | Remove a hardlink table entry once all its links are copied. | `fx-core` `copy/pipeline/links.rs` | About 10 MB per 100,000 link groups | Medium |
| M23 | Do not store each folder's paths twice in the streaming copy. | `fx-core` `copy/pipeline/streaming.rs`, `dirs.rs` | About 3 MB per 10,000 queued folders | Low |
| M24 | Cancel superseded folder loads. | `fx-app` `explorer/loading.rs` | About 10 MB per 100,000 entries and redundant load | Medium |
| M25 | Drop the children of collapsed tree folders. | `fx-app` `explorer/tree.rs` | Usually under 1 MB, about 15 MB for very wide trees | Low |
| M26 | Cap the set of failed thumbnails. | `fx-app` `thumbnails.rs` | About 1.5 MB per 10,000 failures | Low |
| M27 | Enumerate system fonts only when a fallback is first needed. | `fx-gui` | 2 to 10 MB (low confidence) | Medium |
| M28 | Share the copy request instead of cloning its item list for the thread-spawn failure path. | `fx-core` `copy/mod.rs` | About 24 MB peak per 100,000 selected items | Low |
| M29 | Cap the stored transfer errors and keep exact counts. | `fx-core` `copy/progress.rs` | About 20 MB per 100,000 errors beyond the cap | Product decision: truncates the copied report |

## Risk notes for open items

- **M01:** Folders full of huge images fill more slowly.
  Rotation and alpha handling move, so EXIF orientation and transparent images need tests.
  Progressive JPEGs still keep full-resolution coefficients, and only the shared decode limit bounds that.
- **M04:** `glow` can fail on Windows virtual machines or remote desktop without OpenGL 2, and macOS must stay on `wgpu`.
  It also widens the font atlas, so combine it with M21.
  Measure RSS for both variants first.
- **M05:** Switching to an unloaded tab shows a reload, and scroll position and selection must survive it.
  Unloaded tabs are no longer watched.
- **M07, M09, M22, M23:** These touch the copy engine, where a mistake can lose or duplicate data.
  Keep `tests/copy.rs` green for every schedule and method.
  For M22, count a link only after it succeeded.
- **M10:** The effect depends on the allocator and workload.
  Trimming costs time, so run it only when the thumbnail queue is empty.
- **M12:** Every user of `size`, `modified` and `created` changes, and the oracle test reads `inode`.
  Check that a 16-bit name length is enough on all three systems.
- **M13:** More seeks on spinning disks, so benchmark on real hardware.
- **M15:** Han glyph selection can differ, so check Chinese text by eye.
- **M18:** Linux backend only, covered by `tests/oracle.rs`.
- **M19:** A filter or refresh must keep restoring the selection by name.
- **M20:** Changes a type used by `fx-app`, `fx-gui` and `fx-cli`.
- **M21:** Very large glyph sets recycle the atlas sooner.
- **M24:** A cancel race must not leave a tab stuck in the loading state.
- **M27:** The first missing glyph may stall a frame.

## Related finding that is not about memory

With two windows in the Icons view, each calls `want_thumbnails`, which replaces the one shared queue.
The window drawn last wins and can cancel the other window's pending thumbnails.
This is from reading the code and has not been reproduced.

## Checked and fine

The name arena, the `u32` index vectors in views, history (capped at 500), notices (capped at 50), logging (no memory buffer), translations (only used languages are parsed), the rayon pools, the directory read buffers, the watcher and the renderer's MSAA, depth and stencil settings (all off) need no change.
