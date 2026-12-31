# Features

A tour of the fx File Manager, one picture per feature.
All files, folders and drives shown are made up.

## Main window

fx reopens each window at the size it had when you closed it, and the sidebar at the width you dragged it to.

![Main window with menu bar, tabs, toolbar, sidebar, file list and status line](images/features/overview.png)

## Navigation


### Tabs

Every tab has its own folder and history.

![Three tabs open](images/features/tabs.png)

Drag a tab to reorder it, or drop it onto the tab strip of another fx window to move it there.
A line marks where it will land.
Drop it outside every fx window to tear it off into a window of its own, placed at the pointer.
"Move to new window" in the tab's context menu does the same, and is the way to do it on Wayland.

![Tab context menu with Add tab to new group, Move to new window and Close tab](images/features/tab-menu.png)

The tab keeps its history, selection and view, and a window that loses its last tab closes.
A window's only tab is not torn off.

Limits:

- Tabs move only between windows of the same fx process, opened with New window.
  Processes started with `--multi-instance` cannot exchange tabs; by default all launches share one process, see [single-instance mode](#single-instance-mode).
- On a Wayland session without XWayland, tabs cannot be moved between windows by dragging, and neither can dragged files.
  Reordering within a window still works, and the context menu entry moves a tab to a new window.
- Dropping a tab on a part of an fx window that is not a tab strip does nothing.

#### Single-instance mode

By default fx runs as a single instance: a second launch asks the running process to open a window at the requested folder and exits.
All windows then belong to one process, so tabs can be dragged between them, the clipboard and the transfer queue are shared, and one process writes the session and bookmarks.

- `fx-gui --multi-instance [FOLDER]` starts an independent process for that launch.
  `--` ends the options, for a folder that is named like one.
- `single_instance = false` in `settings.toml`, or clearing "Open new launches in the running process" in Settings, turns the mode off for every launch.
  `--single-instance` turns it on again for one launch.
  The flags win over the setting.
- Only launches in this mode take part.
  A process started with `--multi-instance` neither accepts nor forwards requests, so its tabs cannot move to other windows and it can still overwrite `state.toml`.
- If the running process does not answer within two seconds, the new launch opens as a normal process, so fx always starts.
  After the running process ends, the next launch takes over.
- Only your own user can reach the running process: it listens on a socket in `$XDG_RUNTIME_DIR` (or the config directory) with owner-only rights on Linux and macOS, and on a named pipe with an owner-only access list on Windows.
- The window manager may keep the new window behind others.
  fx asks for attention in that case.

A crash of the one process closes every window and stops running transfers.

#### Tab groups

Tabs can be collected into named, colored groups, as in Firefox.

- Create a group with "Add tab to new group" in a tab's context menu or the command palette, or by dropping a tab onto the middle of another tab that is in no group.
  The group editor opens, and Cancel takes the group away again.
- The context menu of a tab also moves it to another group, removes it from its group or closes it.
- Dragging a tab into a group makes it join, and dragging it out makes it leave.
- Click a group's chip to collapse or expand it.
  A collapsed group shows only its chip, and the active tab if that is a member; Ctrl+Tab passes over the hidden tabs.
- Drag a chip to move the whole group, also into another window.
- Right-click a chip to rename or recolor the group, open a new tab in it, move it to a new window, save and close it, ungroup its tabs or delete it.
- A saved group is listed in the "List all tabs" menu with its name, color and number of tabs.
  Clicking it opens its folders again and removes it from the list.
  Only the folders are saved, not history or selection.
- Open groups, whether they are collapsed, and saved groups survive a restart.

#### Many tabs

Tabs shrink evenly as the strip fills up, with long titles cut off and the full path in a tooltip.
Once they are at their narrowest the strip scrolls and the tabs widen again: use the arrows beside it, which move by one tab, or the mouse wheel, or drag a tab or group near either end.
The active tab is always scrolled into view.
"List all tabs" at the far right shows when the strip scrolls or there are saved groups.

### Breadcrumbs

Click a segment to jump to that folder.

![Breadcrumb bar](images/features/breadcrumbs.png)

### Typing a path

Click the empty part of the breadcrumb bar to type or paste a path.

![Path input](images/features/path-edit.png)

Suggestions appear under the field while you type.
Right after the click they list the 10 most recently visited folders, or the subfolders of the current folder when there is no history.
Once you type, they list up to 10 subfolders of the folder you are typing in, including archives that can be browsed.
Names starting with your text come first, then names containing it, and recently visited folders lead each group.
Up and Down choose a row, Tab completes it, and Enter or a click goes there.
Escape closes the list, and a second Escape closes the field.
Hidden folders appear when hidden items are shown, or when you type a leading dot.
Recent folders are kept across restarts.

### Sidebar

Places, bookmarks, servers, devices and network drives, each expandable as a folder tree.

![Sidebar with an expanded folder](images/features/sidebar.png)

The Servers group lists saved servers, and the Devices group the volumes of the computer.

![Sidebar with the Servers and Devices groups](images/features/sidebar-servers.png)

Settings can reorder the groups and hide the ones you do not use, see [Settings](settings.md#sidebar).

### Devices and network

The Devices group lists the volumes of the computer, optical drives and, where the OS allows, phones and cameras.
Local and removable devices show a capacity bar and the free space, which turns red under 10%.
A removable device has an eject button, and every device has a context menu with the action the OS offers: eject, safely remove, unmount or disconnect.
A device that goes away shows a banner with a Reconnect button where the OS can reconnect it.
The Network group lists mapped drives and mounted network file systems.
On Windows, "Connect network folder…" maps an SMB share, phones open through the portable device interface, and files of a sync provider show whether they are on the computer, with a menu to keep them or free the space.
See [Devices and network](devices.md).

### Remote servers

Connect to Server (Ctrl+Shift+S) opens folders on SSH/SFTP, FTP/FTPS, WebDAV, S3 and Google Drive servers as ordinary tabs.
Type or paste a saved server, an SSH alias, `user@host` or a URL, or pick a connection type for a form.
Saved servers appear in the Servers group of the sidebar, with a colour and an icon you choose, and secrets go to the keychain of the OS.
Copy, move, rename, delete and drag and drop work on servers, also between two servers, and use the server's own copy and move where it has them.
The path bar shows a chip with the server, and a banner offers Reconnect when a connection drops.

![Connect to server dialog with the connection type list, an address field and the saved servers](images/features/connect-dialog.png)

See [Remote servers](remote.md), which includes the setup of a Google Drive client.

## File list


### Columns

Name, extension, size, modification time, creation time and age.
The creation time stays empty where the filesystem does not record one, and inside archives.
Each optional column can be switched off in the settings.

![File list columns](images/features/columns.png)

### Sorting

Sort from the toolbar menu or by clicking a column header.

![Sort menu](images/features/sort-menu.png)

### Filter

Narrows the current folder as you type.

![Filtered file list](images/features/filter.png)

### Type to select

Start typing a name to jump to it, in the file list or the folder tree.

![Entry selected by typing](images/features/type-to-select.png)

### Hidden items

Shown on demand.

![Hidden folders in the list](images/features/hidden-files.png)

### Density

Compact (default, seen above) or comfortable rows.

![Comfortable row height](images/features/density-comfortable.png)

### Icons view

Each tab shows its folder as Details or as Icons: a grid of tiles with a preview or the file type icon, and the name below.
Switch with the View button in the command bar, the View menu, Ctrl+1 and Ctrl+2.
Ctrl+wheel changes the tile size; the arrow keys move through the grid.
Ctrl+wheel up over the Details list switches to Icons, and Ctrl+wheel down past the smallest tiles switches back to Details.
Previews come from the operating system where it has them, so videos, PDFs and documents get one too: the shell thumbnail cache on Windows, QuickLook on macOS, and the shared `~/.cache/thumbnails` on Linux (with the tumbler service for non-images).
Images without a cached thumbnail are decoded by fx; on Linux the result is written back to the shared cache.

![Documents folder in the Icons view](images/features/icons-view.png)

### Preview pane

F11 or View > Preview shows a pane on the right with the focused file: text, rendered Markdown and HTML, images, a still of documents and videos from the operating system, or its size for anything else.
For Markdown and HTML, a switch at the top of the pane shows the source instead, until fx closes.
HTML is a still picture taken by an installed browser (Edge, Chrome, Chromium, Brave or Firefox), without scripts, network access or clickable links.
Without such a browser the source shows.
Details are in [Layout](layout.md#preview-pane).

![Preview pane showing a text file](images/features/preview-pane.png)

## Menus and commands


### Menu bar


![File menu](images/features/menu-file.png)

![View menu](images/features/menu-view.png)

### Context menu


![Context menu of a file](images/features/context-menu.png)

You can add your own entries, such as "Open in VS Code" or "Terminal here", to the menus of files, folders and the empty area of a folder.
See [Context menu](settings.md#context-menu).

### Command palette

Ctrl+Shift+P lists every command by name.

![Command palette](images/features/command-palette.png)

## File operations


### New folder


![New folder dialog](images/features/new-folder.png)

### Rename

The name is preselected without its extension.
With two or more items selected the same command opens [Bulk rename](#bulk-rename).

![Rename dialog](images/features/rename.png)

### Bulk rename

F2 with two or more items selected opens the bulk rename window.
With one item F2 still opens the single rename dialog.
The window shows the rule chain on the left and a live preview on the right.
Nothing touches the disk until you press "Rename N items" or Ctrl+Enter.

![Bulk rename window with three rules and the preview of three renamed photos](images/features/bulk-rename.png)

#### Rules

A chain is an ordered list of rules that run top to bottom on the name without its extension.
Each rule can be switched off, moved up or down and deleted.
A folder's whole name counts as its stem.

- Replace: find and replace text.
  Options are Regex, Match case, First match only and Include extension.
  With Regex on, `$1` style capture groups work in the replacement.
- Insert: add text at the start or at the end.
- Number: add a zero padded counter at the start, at the end or in place of the name.
  Set the start value, step, digits and separator.
- Change case: lower, UPPER, Title or Sentence case, optionally including the extension.
- Extension case: lower or UPPER case extension.

The replacement text of Replace and the text of Insert are templates.
A token is replaced before capture groups are substituted, and a `$` in a token value is never read as a group reference.
fx compiles the regex and the templates once per change of the chain, not per file.

#### Tokens

A token is `{key}` or `{key:format}`.
The "{ }" button next to a template field lists every token and inserts it at the cursor.

| Token | Value |
| --- | --- |
| `{name}` | Name without extension |
| `{ext}` | Extension |
| `{parent}` | Name of the parent folder |
| `{n}` | Counter, starting at 1; `{n:000}` pads with zeros |
| `{modified:FMT}` | Modified date |
| `{created:FMT}` | Creation date, not available on every Linux filesystem |
| `{exif.date:FMT}` | Date taken (EXIF `DateTimeOriginal`) of JPEG and TIFF based files |
| `{exif.camera}` | Camera model (EXIF `Model`) |
| `{id3.artist}`, `{id3.album}`, `{id3.title}` | ID3 tags of MP3 files |
| `{id3.track:00}`, `{id3.year}` | ID3 track number and year |

A date format uses `YYYY`, `MM`, `DD`, `HH`, `mm` and `ss`.
The default is `YYYY-MM-DD`.
ID3v2 is read first, with ID3v1 as fallback.

fx reads metadata only when the chain uses a metadata token or the order is "Date".
It reads headers only, on a background thread, and caches the values while the window is open.
Until it is done the preview shows "Reading metadata" and Rename is disabled.

#### Scope and order

"Include folder contents" (off by default) also renames the items inside the selected folders, recursively.
The walk runs on a worker thread and stops when the window closes.
Symlinked folders are not followed, and hidden items follow the show-hidden setting of the tab.
The Files, Folders or Both filter applies to every item, including the selected ones.
"Restart counter per folder" starts the counter again in each folder.

The Order setting decides the counter order inside each folder: as listed, by name, or by date (date taken, else the modified date).

#### Preview

The preview has the tabs All, Changed and Problems.
Untick a row to skip it.
A skipped row keeps its name and does not advance the counter.
Rows are virtualised, so thousands of rows stay smooth.
The plan is recomputed only when an input changes.

Each row has one of these statuses:

- Unchanged: the new name equals the current name.
- Skipped: unticked.
- Pending: the metadata it needs is still loading.
- Invalid: the new name is empty or has a separator, as in the single rename dialog.
- Duplicate: two items get the same name in one folder.
  The comparison ignores case, so the preview never promises what another platform would refuse.
- Already exists: the target exists on disk and is not itself being renamed.
  fx checks only targets that changed and are not sources, so it does not stat unchanged files.
- Missing token: a token has no value for this file, for example `{exif.date}` on a text file.
- Invalid regex.

Rename is disabled while a ticked row has a problem.
Fix it or untick the row first.

#### Presets

The header has a preset menu, "Save preset" and "Delete preset".
Saving under an existing name asks before it overwrites.
Editing a loaded chain switches the menu back to "(none)".
fx restores the last used chain the next time the window opens.
Presets are stored in `settings.toml`, see [Settings](settings.md#bulk-rename).

#### Execution

The renames run on the worker thread, one rename call per item.
Folders are processed deepest first, so renaming a folder never invalidates the paths of items still to be renamed inside it.

- fx never overwrites: every rename fails instead of replacing an existing target.
- Chains (a to b, b to c) are ordered so each target is free when its turn comes.
- Swaps and cycles (a to b, b to a) go through a temporary name `.<name>.fxtmp-<n>` in the same folder.
- A case-only rename (`photo.jpg` to `Photo.jpg`) on a case-insensitive filesystem goes through a temporary name as well.
  The single rename dialog uses the same code.
- The first error stops the run and fx rolls back the finished steps in reverse order.
  The notice says how many items were renamed and which items stayed changed if the rollback failed.
- The files are checked again right before the run, because the folder may have changed while the window was open.

The renamed items stay selected afterwards.

### Delete

Items go to the Trash by default.
On a server without a trash (all but Google Drive) the confirmation says that the items are deleted permanently.

Undo puts items that went to the local Trash back where they were, and redo moves them to the Trash again.
Undoing a copy sends the copies to the Trash, and redo restores them.
Undo never replaces anything: if the original path is taken again, fx reports it and leaves the item in the Trash.
A copy that was changed after it was created is not sent to the Trash, and redo only moves an item back to the Trash if it is still the one that was restored.
fx finds the trashed item again by its original path and deletion time.
If two items with the same original path went to the Trash in the same second, fx cannot tell them apart, so it keeps no undo for that delete and says so.
Permanent deletes, and deletes on servers, cannot be undone.
On Linux and Windows fx lists the Trash once per delete to find the items.
On macOS the system reports where each item landed.

![Delete confirmation](images/features/delete-confirm.png)

### Properties

Alt+Enter, or "Properties" in the context menu, opens a window of its own for the selection.
It does not block the file window, several can be open, and asking for the same selection again focuses the open one.

![General tab of the Properties window](images/features/properties-general.png)

- General: name (editable), type, location, size, dates and volume; for a folder, size and contents are counted in the background.
- Permissions (Linux and macOS): owner, group, access bits and special bits, the access control list (read-only), and on Linux the security context.
- Security (Windows): see below.
- Sharing (one folder only): who else can reach the folder over the network; see below.
- Details (one item only): inode, device, mount options and extended attributes; macOS is described below.

![Permissions tab with owner, group, access and special bits](images/features/properties-permissions.png)

Permissions can be changed by their owner (or root).
Boxes and the octal field stay in step, and the group can be set to one of your own groups.
The owner is fixed, because giving a file away needs root and fx never elevates.
With several entries a differing box shows as mixed, and only the boxes you change are applied.
For folders, the changes can also go to everything inside after a confirmation.
Symbolic links are never followed, and entries that could not be changed are counted and the first one is named.
The tab says why when it is read-only: someone else's entry, a symbolic link, or a file system that does not store permissions.

On Windows, General also shows the size on disk and the attributes read-only, hidden, system (fixed), archive and not indexed.
The Security tab lists the owner and the users and groups of the access list.
Basic rights can be allowed or denied for the chosen account, inherited ones are shown but fixed, and accounts can be added by name or removed.
"Replace permissions on everything inside" drops the own entries of everything in a folder after a confirmation, without following links or junctions.
Without the right to change permissions the tab is read-only, and "Advanced" opens the Windows dialog.
Details shows the file ID, volume, hard links, short name, version info of programs and libraries, and alternate data streams, where "Unblock" removes the download mark at once.
Digital signatures are not shown.

On macOS, General also has the flags Locked and Hidden, which only the owner can change; with several items a differing flag shows as mixed.
Apply unlocks before the other changes and locks after them.
Details shows the volume, the uniform type identifier, where a file was downloaded from, its tags, the quarantine mark and the other extended attributes.
"Remove quarantine" takes effect at once.
"Hide extension" is not offered.

On Linux, the Sharing tab (shown for a single folder) edits Samba usershares (`net usershare`): sharing on or off, name, comment, and who has read-only, full or denied access.
Guest access is offered only where Samba allows it, and the network paths of a share can be copied.
![Sharing tab](images/features/properties-sharing.png)

Without Samba or the right to share, the tab shows the commands to install it, join the `sambashare` group and set a Samba password; fx never runs them.
"Also grant the folder permissions these users need" is off by default and asks first.
It adds read and enter access (plus write for full control) for the group and others of that folder only, not of its parents, and only after the share was written.
On Windows and macOS the tab is read-only and shows whether the folder is shared and who has access.
Buttons open the Windows sharing dialog and the Network and Sharing Center, or the Sharing pane of macOS System Settings.
Reopen the window to see changes made there.

A folder with entries that fx cannot read says how many, and the General tab lists the first 100 with the reason the operating system gave.
The list scrolls, the copy icon of a row copies its path, and "Copy list" copies every row as path and reason, one per line.

![General tab listing the entries that could not be read](images/features/properties-unreadable.png)

Click a row, or press Enter while it is focused, to copy its value.
"Copy all" copies every tab as aligned text.
Several selected items show a combined summary, with "(mixed)" where they differ.

![Properties of two selected files](images/features/properties-several.png)

### Copy, cut and paste

Ctrl+C, Ctrl+X and Ctrl+V work on the selected files, also to and from other file managers through the system clipboard.
On Windows and Linux, cut works across programs too: a file cut in fx is moved by the file manager you paste it into, and the other way round.
The macOS pasteboard has no notion of cut, so there it is remembered by fx only: other programs paste a copy.
On macOS the shortcuts use Cmd instead of Ctrl.

### Undo and redo

Ctrl+Z takes back the latest rename, bulk rename, new folder or move, and Ctrl+Shift+Z or Ctrl+Y does it again.
The Edit menu names the operation, for example "Undo Rename a.txt to b.txt", and is disabled when there is nothing to undo or redo.
Undo never replaces anything: if a name was taken in the meantime, the entry is dropped and a notice says why.
While a text field has the keyboard, Ctrl+Z belongs to the field and file undo does not fire.
On macOS the shortcuts use Cmd instead of Ctrl.
Undo and redo are refused while a file operation or transfer runs.

#### Undo on servers

Renaming, creating a folder and moving items inside one server are recorded and undone through that server's connection, using the server's own rename.
Undo removes a new folder only while it is empty, and never replaces an entry that took the old name.
A move is recorded when the server does it in one step; a move that has to copy and delete is not.
If the connection is lost or read-only, undo and redo are refused with a notice and the entry stays in the history, so it can be replayed after reconnecting.
Deletes on a server, copies, transfers between this machine and a server or between two servers, and anything inside an archive are not recorded.

#### Undo history

Edit > Undo history (command `undo_history`, no default shortcut) lists the last 50 operations of this session, newest first.
The redo stack is shown above the blue marker, in grey italics; the undo stack is below it, and the marker sits on the next entry to undo.
Click a row, then use **Undo to here** (an entry of the undo stack) or **Redo to here** (an entry of the redo stack).
The entries run one job at a time and stop at the first failure.
The failed entry is dropped and the reason is shown in the window.
The buttons are disabled while a job or transfer runs.

### Drag and drop

Dropping moves; hold Ctrl (Option on macOS) to copy.
The label beside the pointer says what a drop would do once the pointer is on a folder; elsewhere it only counts the items.

Drag one or several files out of the fx window to open them in another program or to add them there, for example to a playlist.
The other program always gets a copy, so the files stay in their folder.
On Windows this also works while the other program lies in front of the fx window.

![Dragging a file onto a folder](images/features/drag-and-drop.png)

### Transfers

Copies and moves run in the background and can be paused or cancelled.
See [Copy engine](copy-engine.md).

![Transfer progress](images/features/transfer.png)

### Conflicts

Decide per file, or once for all remaining conflicts.

![Conflict dialog](images/features/conflict.png)

## Search

Ctrl+F searches below the current folder, without an index.
Results stream in while the walk runs.

![Search results with highlighted matches](images/features/search.png)

### Wildcards

`*` and `?` turn the query into a wildcard match.

![Wildcard search](images/features/search-wildcard.png)

### No matches


![Empty search result](images/features/search-no-matches.png)

### Unreadable folders

Folders that could not be read are listed with the reason.

![Unreadable folder list](images/features/search-unreadable.png)

### Searching a whole drive

A notice appears before the first search from a filesystem root.

![Root search notice](images/features/search-root-notice.png)

## Themes

27 themes are [built in](themes.md#built-in-themes), including popular editor color schemes, and you can [write your own](themes.md).
All of them are shown here.

### Nord Dark

![Nord Dark theme](images/features/theme-nord-dark.png)

### Nord Light

![Nord Light theme](images/features/theme-nord-light.png)

### Solarized Dark

![Solarized Dark theme](images/features/theme-solarized-dark.png)

### Solarized Light

![Solarized Light theme](images/features/theme-solarized-light.png)

### Dracula

![Dracula theme](images/features/theme-dracula.png)

### Gruvbox Dark

![Gruvbox Dark theme](images/features/theme-gruvbox-dark.png)

### High Contrast

![High Contrast theme](images/features/theme-high-contrast.png)

### VS Code Dark

![VS Code Dark theme](images/features/theme-vscode-dark.png)

### VS Code Light

![VS Code Light theme](images/features/theme-vscode-light.png)

### One Dark

![One Dark theme](images/features/theme-one-dark.png)

### One Light

![One Light theme](images/features/theme-one-light.png)

### GitHub Dark

![GitHub Dark theme](images/features/theme-github-dark.png)

### GitHub Light

![GitHub Light theme](images/features/theme-github-light.png)

### Monokai

![Monokai theme](images/features/theme-monokai.png)

### Tokyo Night

![Tokyo Night theme](images/features/theme-tokyo-night.png)

### Catppuccin Mocha

![Catppuccin Mocha theme](images/features/theme-catppuccin-mocha.png)

### Catppuccin Latte

![Catppuccin Latte theme](images/features/theme-catppuccin-latte.png)

### Night Owl

![Night Owl theme](images/features/theme-night-owl.png)

### Cobalt2

![Cobalt2 theme](images/features/theme-cobalt2.png)

### SynthWave '84

![SynthWave '84 theme](images/features/theme-synthwave-84.png)

### Material Palenight

![Material Palenight theme](images/features/theme-palenight.png)

### Ayu Mirage

![Ayu Mirage theme](images/features/theme-ayu-mirage.png)

### Rosé Pine

![Rosé Pine theme](images/features/theme-rose-pine.png)

### Rosé Pine Dawn

![Rosé Pine Dawn theme](images/features/theme-rose-pine-dawn.png)

### Everforest Dark

![Everforest Dark theme](images/features/theme-everforest-dark.png)

### Kanagawa

![Kanagawa theme](images/features/theme-kanagawa.png)

### Gruvbox Light

![Gruvbox Light theme](images/features/theme-gruvbox-light.png)

## Languages

English, German, Spanish, French, Ukrainian and Simplified Chinese.
Here: German.

![German user interface](images/features/language.png)

## Settings

All options are described in [Settings](settings.md).

### General


![General settings](images/features/settings-general.png)

### Appearance


![Appearance settings](images/features/settings-appearance.png)

### Fonts


![Fonts settings](images/features/settings-fonts.png)

### Listing


![Listing settings](images/features/settings-listing.png)

### Behavior


![Behavior settings](images/features/settings-behavior.png)

### Copy and move


![Copy and move settings](images/features/settings-copy-and-move.png)

### Search


![Search settings](images/features/settings-search.png)

### Servers

Connection timeout, keep-alive, parallel transfers, remote thumbnails and how remote tabs are named and restored, see [Settings](settings.md#servers).
The page also opens the list of saved servers.

### Keyboard


![Keyboard settings](images/features/settings-keyboard.png)

## About


![About window](images/features/about.png)

## Console app

The `fx` binary lists, walks, searches, copies and moves from the command line, see [Console app](console.md).
