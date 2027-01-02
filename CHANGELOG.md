# Changelog

All notable changes to fx are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.21.2] - 2027-01-02

### Fixed

- The quick filter is cleared when you change folder; a filter left over from another folder made the new one look empty (#143).

## [0.21.1] - 2027-01-01

### Changed

- The sidebar has its former padding again (#142).

### Fixed

- The sidebar always expands to the folder fx starts in; it sometimes stayed collapsed (#142).

## [0.21.0] - 2027-01-01

### Added

- Your own entries in the context menus of files, folder backgrounds and the sidebar, edited on the new "Context menu" settings page or in `settings.toml` and drop-in files (#138).

### Fixed

- A file that another program adds right after fx opened the folder shows up at once (#139).
- A `settings.toml` that cannot be read is copied to `settings.toml.corrupt` before fx saves over it (#138).

### Security

- Updated `zbus` for RUSTSEC-2026-0752 (#139).

## [0.20.1] - 2026-12-31

### Added

- Releases contain an unsigned macOS disk image for Apple Silicon again (#135).

### Changed

- The label beside the pointer only says "Move" or "Copy" where a drop does that; elsewhere it counts the dragged items (#137).
- The toolbars and the sidebar have less padding (#136).

### Fixed

- Dragging files from a network drive into another program no longer closes fx on Windows (#137).
- Files can be dragged into a program that lies in front of the fx window on Windows (#137).

### Security

- Updated `zbus` and `zvariant` for RUSTSEC-2026-0740 and RUSTSEC-2026-0741 (#135).

## [0.20.0] - 2026-12-29

### Added

- The preview pane renders Markdown and HTML files, and HTML pages get thumbnails (#132).

### Changed

- Tabs are outlined, so they stand out from the strip behind them (#133).
- Scroll bars are wider and their handles are easier to see (#133).

### Removed

- macOS builds and release assets. macOS is no longer supported.

## [0.19.0] - 2026-12-29

### Added

- "Dark" and "Light" themes (#129).

### Changed

- The whole interface uses the egui-theme design system: controls, dialogs, icons, notifications and the Settings window (#129).
- Settings apply at once; the OK, Apply and Cancel buttons are gone (#129).
- Tabs look like browser tabs and flow into the toolbar, with scroll arrows when they overflow (#129).
- Menus are more compact (#129).
- Checkboxes are switches, and notifications are closed with their close button (#129).
- Building from source needs Rust 1.100 (#129).

### Fixed

- The drag label and several cut-off translations (#129).
- FTP listing lines that are not entries are skipped (#127).

### Security

- The system keychain is accessed through keyring-core, which drops a vulnerable zbus version (RUSTSEC-2026-0724) (#130).

## [0.18.0] - 2026-12-10

### Added

- The window size and the sidebar width are restored on start; the size of each further window is saved with the session (#111).
- The Properties window lists the entries that could not be read, with their OS error and a Copy list action (#112).
- The preview pane shows a system still for documents, videos and other files the built-in decoder cannot read (#109).
- Ctrl+wheel up in the Details view switches to Icons, and zooming out past the smallest icons switches to Details (#111, #113).

### Fixed

- Preview images, stills and info cards are centered in the pane.

### Changed

- Build artifacts unused for a week are pruned after host builds, tests and lint (`make prune`) (#111).

## [0.17.0] - 2026-12-08

### Added

- Undo and redo for local file operations, trash deletes and copies, and operations on servers (#104, #105, #107).
- Undo shortcuts, an Edit menu and an undo history window (#106).
- An asynchronous, cancellable preview pane for text and images (#101).

### Changed

- Folders without change notifications are polled; folders with notifications are not (#100).

## [0.16.0] - 2026-12-05

### Added

- Remote file systems: SFTP, FTP/FTPS, WebDAV, S3 and Google Drive open as tabs, with a Connect to Server dialog, saved servers and copy and move between local and remote folders (#97).
  The `fx` console app lists and walks saved servers by location URL.
- A Devices view in the sidebar with free space bars, and eject, unmount or disconnect per device (#97).
  Windows also shows cloud placeholder status with pin actions, and browses portable devices.
- Bulk rename (F2 on two or more items) with a rule chain, EXIF and ID3 tokens, presets and a live preview (#96).
- Tab tear-off: drop a tab outside every window, or use "Move to new window", to open it in a window of its own (#94).
- Separate settings for the sidebar free space bar and its value (#98).

### Changed

- fx now runs as a single instance by default, so tabs can move between windows (#94).
  Use `--multi-instance` for one independent launch, or set `single_instance = false`.
- The Connect dialog is a closable window with drop-downs for connection types and SSH config hosts (#98).
- The user guide has pictures of bulk rename, the Connect dialog, saved servers, archives, the tab menu and every settings page.
- Releases include a Windows MSI installer next to the zip: it installs fx and fx-gui to Program Files and adds a Start menu shortcut.
- Release binaries are smaller and start faster: symbols are stripped and the glow renderer replaces wgpu (#98).

### Fixed

- The rule cards of the bulk rename window wrapped one letter per line, and its headings had no spacing.
- The Keyboard settings picture showed the Servers page.

## [0.15.0] - 2026-12-02

### Added

- The folder tree context menu has Cut, Copy, Rename, Compress to zip, Compress… and Properties (#92).
  Archives made from the tree are created next to the folder.

## [0.14.0] - 2026-12-02

### Added

- A Properties window of its own (Alt+Enter) with General, Permissions, Sharing and Details tabs (#87).
  Permissions can be edited, also for everything inside a folder, and Samba usershares can be managed on Linux.
  Windows shows the access list, macOS the flags and quarantine mark.
  Values copy with a click, and several items show a combined summary.

### Changed

- The user guide has new screenshots, pictures of the Properties window and of all 27 themes, and the look of florian-kraemer.net (#90, #91).

## [0.13.0] - 2026-12-01

### Added

- Folder suggestions under the path bar: recently used folders on click, matching subfolders while typing (#84).
- A Created column in the file list, hidden until enabled in the settings (#85).
  Properties shows the creation time too.

### Changed

- The sort direction in the column header is drawn with icons (#86).

### Fixed

- Hiding a column no longer resets the sort order unless it is the sorted column (#85).

## [0.12.0] - 2026-12-01

### Added

- Open zip, tar, tar.gz and tar.zst archives as read-only folders (#83).
- Extract a whole archive or a selection, in the background with progress and cancel (#83).
  Copy, paste and drag out of an archive extract too.
- Compress files and folders into zip, tar, tar.gz or tar.zst (#83).
- Cut works across programs on Windows and Linux (#82).

### Changed

- Copy, cut and paste use the system clipboard, so files can be copied between fx and other programs (#81).
- Default shortcuts on macOS use Cmd instead of Ctrl; tab switching stays on Ctrl (#82).
- Files copied to the clipboard on Linux keep symlink paths instead of resolving them (#82).
- A Linux Wayland session without an X server no longer shares files through the system clipboard (#82).

### Fixed

- Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste files again (#81).

### Security

- Update `url` to 2.5.9 (RUSTSEC-2026-0592), and audit dependencies in CI (#83).

## [0.11.0] - 2026-11-30

### Added

- Tab groups: group tabs from the tab menu, name and color them, and drag tabs into, out of and between groups (#78).
  Open groups are restored after a restart, and groups can be saved, closed and reopened.
- A list at the end of the tab strip with all tabs and saved groups (#78).
- Drag and drop tabs to reorder them or move them to another window (#71).
- 20 built-in themes based on popular editor color schemes (#70).

### Changed

- Tabs shrink to fit, and the tab strip scrolls when they do not (#78).
- Transfers, thumbnails, icons, listings and search use less memory (#75).

### Fixed

- Copied FIFOs and device files keep their permissions (#76).
- Link lengths no longer count towards the byte total of a transfer (#76).

## [0.10.1] - 2026-11-27

### Fixed

- Icon tiles keep their size while the window resizes, and Ctrl+wheel zooms the icon view smoothly (#68).
- Names of selected icon tiles are readable in all built-in themes (#68).
  Themes gain a `selection_text` color.

## [0.10.0] - 2026-11-27

### Added

- Icons view with thumbnails, next to the Details view (#67).
  Switch with Ctrl+1 and Ctrl+2, the command bar or the View menu, and resize the tiles with Ctrl+wheel.
  Thumbnails come from the operating system's thumbnail service where available.
- Settings for the default view, icon size and thumbnails, including thumbnails on network drives.

## [0.9.1] - 2026-11-26

### Fixed

- Files and folders added, changed or removed outside fx show up right away in all tabs and in the folder tree (#66).

## [0.9.0] - 2026-11-26

### Added

- Match case in the recursive search, as a toggle in the search bar, a setting and `fx find --case-sensitive` (#60).
- Search results highlight the matched part of the name, and unreadable folders are listed (#60).
- Type to select entries in the file list and the folder tree (#62).
- A feature page with screenshots (#65).

### Fixed

- The transfer progress bar no longer shows as full while file sizes are still unknown (#63).
- The path in the properties dialog lines up with the other values (#64).

## [0.8.1] - 2026-11-25

### Added

- The documentation is published as a website on GitHub Pages (#58).

### Fixed

- Text in the filter, path and search inputs is vertically centered (#59).

## [0.8.0] - 2026-11-22

### Added

- Recursive file search with streamed results, opened with Ctrl+F or Ctrl+E, and the `fx find` command (#51).
- Size-capped diagnostic log files and crash logging, with the level set by `FX_LOG` (#57).

### Changed

- Slow filesystem checks run in the background, so slow or unreachable drives no longer block the window (#57).

### Fixed

- Many crash and stability fixes (#57).
- Overwriting a file verifies and flushes the new copy before it replaces the old one (#57).
- A corrupt settings or state file is kept as `.corrupt` instead of being overwritten (#57).

## [0.7.0] - 2026-11-22

### Added

- The folder tree in the sidebar draws the path to the active folder (#52).

## [0.6.0] - 2026-11-22

### Added

- Open with on Linux and macOS, with a notice when no chooser is available.
- Drag the sidebar group headings (Places, Bookmarks, Drives, WSL) to reorder them, and drag bookmarks to reorder those.
- Settings to show or hide each sidebar group.
- The file list columns can be reordered by dragging their headers, shown or hidden from the header context menu or the settings, and resized.
  The order, visibility and widths are saved.

### Changed

- `show_ext_column` and `show_age_column` in `settings.toml` are replaced by `list_columns` and migrate automatically.

## [0.5.1] - 2026-11-21

### Fixed

- The toolbar back, forward, up and refresh buttons use icons instead of text arrows, which could show as empty boxes with the default font (#40).
  The icons and the toolbar row are also larger.

### Changed

- The About window names the icon sources, Material Icon Theme and Lucide.

## [0.5.0] - 2026-11-21

### Changed

- fx is now licensed under the GPL-3.0-only instead of the MIT license.
- Copies made in the same folder are named "name copy N" (#49, #50).

### Added

- WSL distros appear in their own group in the Windows sidebar.

## [0.4.0] - 2026-11-16

### Added

- Drag files out of fx into other programs, such as an email client (#46).
  Windows and macOS use the system drag and drop.
  On Linux fx acts as an X11 drag source, so it runs through X11 when a session offers both X11 and Wayland.
- Drag files between fx windows and drop files from other programs into a window's folder (#44).
- Command palette on Ctrl+Shift+P (#45).
- The fx logo in the README and as the app icon (#42).

### Fixed

- Dropping dragged files on a folder row of the listing now highlights the row and moves or copies the files into it (#47).

### Changed

- Large modules are split, and CI gates complexity and coupling (#43).

## [0.3.0] - 2026-11-15

### Added

- Bookmarks: press Ctrl+D to bookmark the current folder, or use the sidebar context menu to add, rename and remove them (#36).
  Bookmarks whose folder is missing stay in the list, dimmed.
- Right-click a folder in the file list to add it to or remove it from the bookmarks (#39).
- fx reopens the windows and tabs of the last session on startup (#36).
  The new `restore_session` setting turns this off.
  Bookmarks and the session are stored in `state.toml` next to `settings.toml`.

### Changed

- About opens in its own window, which closes with the window's close button, Esc or the Close button (#39).
- Docker release builds keep the cargo target directory between builds, so unchanged dependencies are not recompiled (#38).

### Fixed

- The close button on tabs works, and clicking a tab's title selects it (#37).
- Tabs have even padding on both sides (#37).

## [0.2.0] - 2026-11-15

### Added

- Drag entries from the file list onto a folder in the list or in the folder tree to move them (#33).
  Hold Ctrl (Option on macOS) to copy instead.
  The new `drag_copy_modifier` setting picks the key: `ctrl`, `shift` or `alt`.
- File › New Window (Ctrl+N) opens another window with its own tabs and folder tree (#31).
  All windows share settings, the clipboard and the transfers panel.
- Click beside the breadcrumbs to type or paste a path.
- Delete folders from the folder tree context menu.
- The sidebar lists network shares mapped to drive letters, including A: and B:, with their share name, for example `A: (\\server\data)` (#30).
  The new `show_share_names` setting turns the share name off (Windows only).
- File › Exit, with a bindable `exit` command that has no default shortcut (#30).
- "Open with…" in the file context menu on Windows (#30).
- Rolling `latest` pre-release built from every push to `master`, and arm64 Linux builds.

### Changed

- Menus, context menus, tabs and toolbar buttons use the same padding.
- The About button next to the filter field was removed; About stays in the Help menu and on F1.

### Fixed

- Tabs showing a folder that was deleted move to the nearest existing parent folder.

## [0.1.0] - 2026-11-04

First release.

[0.13.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.10.1...v0.11.0
[0.10.1]: https://github.com/floriankraemer/fx-file-manager/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/floriankraemer/fx-file-manager/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/floriankraemer/fx-file-manager/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/floriankraemer/fx-file-manager/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/floriankraemer/fx-file-manager/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/floriankraemer/fx-file-manager/releases/tag/v0.1.0
