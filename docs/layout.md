# Layout

- `crates/fx-core`: library with the listing domain, storage detection and strategy, the `list_dir` and `walk` use cases, per-OS backends in `src/sys`, and the EXIF and ID3 header readers in `tags` (`kamadak-exif`, `id3`).
  Its `archive` module browses, extracts and creates zip and tar archives, see `archives.md`.
  Its `fs` module defines the `FileSystem` trait that local and remote folders share, with `Caps` for what a file system can do, and `Location` says whether a folder is local or on a server.
  `copy/remote` transfers between file systems, `devices` finds and ejects devices, `portable` browses Windows phones, `space` probes capacity and `cloud` reads sync placeholder state.
- `crates/fx-thumbs`: thumbnails from the OS cache (freedesktop cache and tumbler on Linux, the Windows shell, QuickLook on macOS) with in-process image decoding as fallback.
  Its `html` module renders an HTML page to an image with an installed browser, for the preview pane.
- `crates/fx-remote`: the providers behind remote servers (SSH/SFTP, FTP/FTPS, WebDAV, S3, Google Drive), the saved-server profile, keychain access and the parsing of pasted addresses, see `remote.md`.
  Each provider is a cargo feature, all on by default.
- `crates/fx-app`: UI-agnostic explorer logic (tabs, history, sorting, filtering, file operations, the pool of server connections, the bulk rename engine in `bulk_rename/`; uses `regex`).
  Its `preview` module builds previews with a chain of loaders, one per kind of file, and parses Markdown with `pulldown-cmark`.
- `crates/fx-gui`: egui/eframe desktop app, binary `fx-gui`.
- `crates/fx-cli`: console app, binary `fx`.
- `crates/icon-theme`: embedded Material icon theme for the GUI.
  Icons the theme lacks come from Lucide, see `icons.md`.

## Preview pane

A pane on the right of the window shows the focused file.
F11, the View menu and the General page of the settings window toggle it, and the `show_preview` setting remembers the choice.
It is hidden by default, resizable, and never takes the keyboard focus from the file list.

- Text files show up to 256 KiB as read-only monospace text, UTF-8 and UTF-16 with a byte order mark.
  A footer names the encoding and says when the text is cut off.
- Markdown (`.md`, `.markdown`, `.mdown`, `.mkd`) is shown rendered.
  Raw HTML in it shows as text, images show as their alt text, and only `http` and `https` links can be clicked.
  As with text, only the first 256 KiB are read.
- HTML (`.html`, `.htm`) is shown rendered, as a still image taken by an installed browser: Edge, Chrome, Chromium, Brave or Firefox on Windows, Linux and macOS.
  Scripts do not run, the page gets no network access, and its links cannot be clicked.
  At most the first 3000 px of the page are shown.
  Without such a browser, on an error, after 5 seconds or for a file above 4 MiB, the source shows instead.
  On Windows, images and style sheets stored next to the page are not loaded, but embedded ones are.
  The first load takes a second or more.
- For Markdown and HTML, the "Rendered" and "Source" switch at the top of the pane changes between the two.
  The choice applies to both kinds and lasts until fx closes.
- Images (PNG, JPEG, GIF, WebP, BMP, TIFF and SVG) are downscaled to at most 1024 px and fitted to the pane without upscaling.
  The caption gives the original size in pixels and bytes.
- Other binary files (PDF, Office and OpenDocument files, videos) show a still the operating system renders: the shell thumbnail on Windows, QuickLook on macOS, tumbler on Linux.
  It is one image, the first page or a video frame, not a viewer.
  Linux serves at most 512 px, and a type no thumbnailer handles falls back to the card below.
- Files above 64 MiB, binary files without a system preview and other types show only their name and size.
- On network storage nothing is read until you press "Load preview".
- Loading runs in the background and is cancelled when the focus moves on, after a short debounce.

## Recursive search

Ctrl+F or Ctrl+E opens a search bar between the toolbar and the list and roots a search at the active tab's folder.
Every keystroke cancels the running walk and starts a new one; there is no index.

Module map, from the bottom layer up:

- `fx-core` `search/query.rs` decides what matches: substring or glob, ASCII case folding unless match case is on, and the byte range to highlight.
- `fx-core` `search/mod.rs` runs `walk_cancellable` with a visitor.
  It sends one `Hits` event per folder, never empty, and one `Unreadable` event per folder that cannot be read.
- `fx-core` `walk.rs` provides `WalkControl`, which holds the cancel flag, the live counters and the storage kind of the root, and the `WalkVisitor` trait that the search implements.
- `fx-app` `search/slot.rs` holds the search of a tab and its generation.
  Events of an older generation are dropped.
- `fx-app` `search/worker.rs` runs one thread per search.
  It drops hidden hits and enforces the result cap before anything reaches the channel.
  The UI drains the channel for at most about 4 ms per frame.
- `fx-app` `search/view.rs` is the state the UI reads: hits in arrival order, unreadable folders (the first 1,000 are kept), status, elapsed time and the selection.
- `fx-app` `explorer/search.rs` holds the use cases: start, restart on setting changes, cancel, clear, open, reveal and the root notice.
- `fx-gui` `views/search/` draws the bar, the results, the status line, the unreadable list and the root notice.
  Views raise a `SearchAction`, and `execute` applies it to the `Explorer`.

Behaviour:

- Results stream in unsorted, in walk order.
  Enter or a double click opens a result: a folder is entered, a file is opened.
  Ctrl+Enter or "Reveal in folder" goes to the parent and selects the item.
- Matches are highlighted in the name column.
- Esc closes the unreadable list if it is open.
  Otherwise it stops a running search and keeps its results.
  Esc again clears the search and restores the folder view.
- Plain text matches the file name as a substring.
  `*` and `?` make it a wildcard match.
  The `glob_scope` setting decides whether the wildcard matches the file name or the path relative to the search folder.
- The `Aa` button turns match case on and off, stored as `search.case_sensitive`.
  Off, matching ignores ASCII case.
- The `* ?` chip is lit while the query is a wildcard.
- The `network` chip and a note show when the searched folder is on a network share.
  The note says the search can take a while, and the Stop button turns red.
  The walk detects the storage kind of its root when it starts, and the view reads it from there.
- The status line shows the state, the match count, the folders walked, the elapsed time and the unreadable count.
  The unreadable count is a link to a list of those folders, with their reasons.
  Past 1,000 folders the list says how many are not shown.
- When the result cap stops the search, the status reads "Stopped at limit" and the list says how many matches it shows.
- When nothing matches, the empty view names the query and says how many folders were searched and how long that took.
- The first search from a filesystem root, such as `/` or `C:\`, waits for a notice.
  The notice shows once per session.
  "Don't show again" turns `warn_root` off.
- Changing show hidden, match case, the wildcard scope or the result limit restarts the searches that are open in all tabs.
- The result limit, the wildcard scope and the root notice are in the Search page of the settings, see `settings.md`.
- `fx find` runs the same search from the console.

## Per-OS listing backends

- Linux: `getdents64` and `statx` via rustix.
- Windows: `GetFileInformationByHandleEx` with `FileIdBothDirectoryInfo`.
- macOS: `getattrlistbulk`.
- `std_fs` is the portable baseline and the test oracle.

## Places, devices and servers

The sidebar has these groups, in this default order: Places, Bookmarks, Servers, Devices, Network and, on Windows, WSL.
Settings can reorder and hide them, see [Settings](settings.md#sidebar).

- **Devices** lists the filesystem root, fixed and removable volumes, optical drives and phones.
  A removable device has an eject button, and local and removable devices show a capacity bar with the free space.
- **Network** lists mapped drives on Windows and network file systems that the OS mounts elsewhere.
- **Servers** lists saved servers and the servers connected right now, with a coloured dot for the server colour and a state marker: connected, connecting, connection lost or not connected.
  A Google Drive account unfolds into My Drive, Shared drives and Shared with me.
  The plus button, and the "Connect to server…" entry, open the Connect to Server dialog (Ctrl+Shift+S).
  The context menu of a server opens it in a tab (or the other pane), starts at the starting or the last folder, edits, tests or disconnects it, opens an SSH terminal for SSH servers, and removes it.
- The old `drives` name in `sidebar_order` and `hidden_sidebar_groups` of `settings.toml` still reads as `devices`.

How devices are found, which actions each OS offers, how free space is measured and what the unavailable-device banner does are in [Devices and network](devices.md).
How servers connect, what they can do and where their secrets live is in [Remote servers](remote.md).

### Remote tabs

A tab on a server looks like a local tab with three differences.

- The path bar starts with a **machine chip**: the icon of the server (its own or the one of its protocol), its name and a state dot, in the server colour.
  Clicking the chip opens the same menu as the sidebar.
  The root of the server has no breadcrumb, because the chip stands for it, and the breadcrumbs after it are the folders of the path.
- The tab carries a dot in the server colour.
  Its title follows `servers.tab_title`.
- A **banner** appears above the list while the connection is lost or not made yet.
  It says "Connection to NAME lost." or "NAME is disconnected.", how old the shown listing is, and offers Details, Cancel and Reconnect.
  The status line then adds the age of the listing, and commands that change the server are disabled.

A folder that fails to list on a removable, network or phone device shows a banner of its own, with Reconnect where the OS has such an action.

Dialogs that belong to servers use the same content padding as the others: Connect to Server (one dialog with a search page and one form per connection type), Disconnect (lists the tabs and transfers that would end), the permanent delete confirmation for servers without a trash, Manage saved servers and Connect network folder (Windows).

## WSL

On Windows, installed WSL distros are listed in their own WSL sidebar group, read from the `Lxss` registry key.
Each entry opens `\\wsl.localhost\<distro>`.
Docker's helper distros are hidden.
WSL paths are treated as network storage.
Dotfiles are not hidden there, since WSL sets no hidden attribute.
