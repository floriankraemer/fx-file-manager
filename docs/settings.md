# Settings

The GUI stores its settings in `<config dir>/fx/settings.toml`.
On Linux that is `$XDG_CONFIG_HOME/fx/settings.toml`, or `~/.config/fx/settings.toml` when `XDG_CONFIG_HOME` is unset.
On Windows it is `%APPDATA%\fx\settings.toml`.
A missing file means defaults.

## Settings dialog

![General page of the settings window](images/features/settings-general.png)

Settings opens in its own window (960x640, at least 600x420), with a search field and the list of categories on the left.
The categories are General, Appearance, Fonts, Listing, Behavior, Copy and move, Search, Servers, Keyboard and Context menu.
Pages are made of titled boxes with one setting per row: the name and its help on the left, a switch, list, slider or field on the right.
Every change applies and is saved at once; there is no OK, Apply or Cancel.
The Keyboard page has one row per command, grouped like the menus, with a shortcut field and the buttons Record, Clear and Reset; Reset all stays above the rows.
The search field finds settings by name and shows every matching group, titled with its category.
Esc closes an open list, then clears the search, then closes the window.

## Language

- `language` (default `"system"`): language of the user interface.
  Values are `"system"`, `"en"`, `"de"`, `"uk"`, `"es"`, `"fr"` and `"zh-CN"`.

`"system"` follows the operating system locale and uses English when that language is not available.
The picker in the General category lists each language under its own name.
A change applies immediately, without a restart.
The German, Ukrainian, Spanish, French and Simplified Chinese texts are machine translated.
See [translating](translating.md) for how to fix or add a translation.

## Appearance

![Appearance page with theme, density, columns and sidebar options](images/features/settings-appearance.png)

- `theme` (default `"nord-dark"`): id of the active theme.
  See [themes](themes.md) for the built-in themes and the format of user themes.
  The old values `"dark"` and `"light"` are still read and map to `nord-dark` and `nord-light`.
- `show_share_names` (default `true`, Windows only): show the network share after a mapped drive letter in the sidebar, for example `A: (\\server\data)`.
  The share name comes from the Windows connection list, so an offline share does not slow the sidebar.

## Sidebar

- `show_free_space` (default `true`): show the free space at the right edge of local and removable devices.
- `show_free_space_bar` (default `true`): show a capacity bar under local and removable devices.
  With both off, no device is measured at all.
  Network drives, phones and servers are never measured, see [Devices and network](devices.md#free-space).
- `sidebar_order` (default `["places", "bookmarks", "servers", "devices", "network", "wsl"]`): top-to-bottom order of the sidebar groups.
  Groups missing from the list are added at the end.
  The old value `"drives"` still reads as `"devices"`.
- `hidden_sidebar_groups` (default `[]`): groups that are not shown, with the same names.

The Appearance page has a switch per group, in the Sidebar box of that page.
Drag a group header in the sidebar to reorder it.
The Servers group lists saved servers and the servers connected right now, see [Remote servers](remote.md).
The Devices and Network groups are described in [Devices and network](devices.md).
`show_share_names` above belongs to the Network group.

## Fonts

![Fonts page](images/features/settings-fonts.png)

- `font_family` (optional string): name of a system font used for the whole UI.
  Unset keeps the built-in font.
- `list_font_size` (default `13.5`): font size of file list rows.
- `tree_font_size` (default `13.5`): font size of folder tree rows.

Font sizes range from 8 to 32.
Values outside that range are clamped on load.

## Listing

![Listing page](images/features/settings-listing.png)

`folder_order` sets where folders sort relative to files:

- `"top"` (default): folders before files.
- `"mixed"`: folders and files sorted together.
- `"bottom"`: folders after files, as in Finder.

`list_columns` (default `["name", "ext", "size", "modified", "created", "age"]`) lists the shown columns of the file list, left to right.
A saved list is kept as it is, so a column added in a newer version, such as `created`, has to be switched on in the settings or the header menu.

`date_format` sets how the Modified and Created columns and tooltips write dates:

- `"locale"` (default): the order of the UI language, for example `04.11.2026 14:30` in German and Ukrainian, `04/11/2026 14:30` in Spanish and French, `2026年11月4日 14:30` in Chinese.
  English keeps `2026-11-04 14:30`.
- `"iso"`: `2026-11-04 14:30` in every language.

Sizes, numbers and timings follow the UI language too (decimal separator, digit groups, unit names such as `Ko` in French).
Sizes always use 1024-based steps, and sorting uses raw bytes.

### Icons view

- `default_view` (default `"details"`): the view a new tab starts in, `"details"` or `"icons"`.
  Each tab keeps its own view; Ctrl+1 and Ctrl+2 switch the active one.
- `icon_size` (default `96`): tile edge of the Icons view in points, 48 to 256, clamped on load.
  Ctrl+wheel over the grid changes it in steps of 16.
- `thumbnails` (default `true`): show previews in the Icons view.
- `thumbnails_on_network` (default `false`): also on network storage, where a preview reads the whole file over the network.

### Preview pane

- `show_preview` (default `false`): show the preview pane on the right of the window, see [Layout](layout.md#preview-pane).
  F11, the View menu and the General page of the settings window toggle it.

## Windows

![Behavior page](images/features/settings-behavior.png)

- `single_instance` (default `true`): later launches of `fx-gui` open a window in the running process and exit, see [single-instance mode](features.md#single-instance-mode).
  A change applies at the next start.
  `--single-instance` and `--multi-instance` override it for one launch.

## Copy and move

![Copy and move page](images/features/settings-copy-and-move.png)

- `conflict_policy` (default `"ask"`): what a paste does when an item with the same name exists.
  Values: `"ask"`, `"skip"`, `"overwrite"`, `"keep-both"`, `"overwrite-if-newer"`, `"skip-identical"`.
  Folders always merge.
- `copy_workers` (default `0`): copy workers per transfer.
  `0` lets the copy engine choose per storage type, see [Copy engine](copy-engine.md).
- `verify_copies` (default `false`): read every copied file again and compare its xxh3 checksum with the source.
  A mismatch removes the bad copy and is reported as an error for that item; a move then keeps its source.
  See [Copy engine](copy-engine.md) for the overhead.
- `drag_copy_modifier` (default `"ctrl"`, `"alt"` on macOS): the key that copies instead of moves when you drop items.
  Values: `"ctrl"`, `"shift"`, `"alt"` (Option on macOS).
  Drag entries from the file list onto a folder in the list or the folder tree; a drop without the key moves them.
  The label at the pointer shows which one a drop does.

## Servers

![Servers page](images/features/settings-servers.png)

The `[servers]` table holds the settings of [remote servers](remote.md).
The Servers page of the settings dialog edits it, and its "Manage saved servers…" button opens the list of saved servers.
The servers themselves are in `servers.toml`, not here.

```toml
[servers]
tab_title = "server_folder"
reopen = "last_folder"
show_ssh_config_hosts = true
restore_remote_tabs = true
connect_timeout_secs = 15
keepalive_secs = 30
parallel_transfers = 4
remote_thumbnails = false
remote_preview_limit_mb = 20
```

- `tab_title` (default `"server_folder"`): how a tab of a remote folder is named.
  `"server_folder"` is the server name and the folder, `"folder"` the folder only, `"server"` the server name only.
- `reopen` (default `"last_folder"`): where opening a saved server starts, `"last_folder"` or `"starting_folder"`.
  The server menu also has both as explicit items.
- `show_ssh_config_hosts` (default `true`): list the `Host` aliases of `~/.ssh/config` in the Connect to Server dialog.
- `restore_remote_tabs` (default `true`): reopen the remote tabs of the last session.
  They stay disconnected until you use them.
- `connect_timeout_secs` (default `15`): how long a connection attempt may take.
  The smallest value is 1.
- `keepalive_secs` (default `30`): seconds between keep-alive probes of an idle connection.
  `0` turns them off, and a dropped connection then shows up on the next request.
- `parallel_transfers` (default `4`): files moved at once on one connection.
  The smallest value is 1.
- `remote_thumbnails` (default `false`): draw thumbnails in remote folders.
  It downloads image data, which costs time and traffic.
- `remote_preview_limit_mb` (default `20`): the largest remote file that is downloaded for a preview.

## Search

![Search page](images/features/settings-search.png)

Recursive search below the current folder lives in the `[search]` table.

- `result_cap` (default `100000`): most matches a search delivers.
  The search then stops and shows that more matches exist.
  Values below `100` are raised to `100`.
- `glob_scope` (default `"name"`): what a wildcard query (`*` or `?`) is matched against.
  `"name"` matches the file name only; `"relative_path"` matches the path relative to the search folder, with `/` as separator on every OS.
  Plain text queries always match the name.
- `case_sensitive` (default `false`): match case, so `a` no longer finds `A`.
  The `Aa` button in the search bar sets the same value.
- `warn_root` (default `true`): show a notice once per session before the first search from a filesystem root such as `/` or `C:\`.
  "Don't show again" sets it to `false`; turn it back on here.

Without `case_sensitive`, matching ignores ASCII case.
Hidden matches follow `show_hidden`: a match counts as hidden when the entry itself is hidden (dot name, or the OS hidden attribute) or when a folder between the search folder and the match starts with a dot.
The OS hidden attribute of such parent folders is not consulted.
Hidden entries and anything below a hidden folder follow `show_hidden`; a leading dot marks an entry as hidden, also on Windows.

## Archives

These limits protect extraction against archive bombs, see [Archives](archives.md).
They have no page in the settings dialog.

```toml
[archive]
max_total_gib = 64
max_entries = 1000000
max_ratio = 1000
```

- `max_total_gib` is the most uncompressed data one extraction writes, in GiB.
  Free space at the destination minus 100 MiB lowers it further.
- `max_entries` is the most entries an archive may hold to be browsed or extracted.
- `max_ratio` is the highest accepted ratio of uncompressed to compressed size, checked once the output passes 1 GiB.

## Bulk rename

The `[bulk_rename]` section holds the state of the bulk rename window and the saved presets.
See [Bulk rename](features.md#bulk-rename) for what the rules do.

- `order` (default `"as_listed"`): counter order inside each folder, `"as_listed"`, `"name"` or `"date"`.
- `restart_per_folder` (default `false`): restart the counter in each folder.
- `window` and `panel_width`: size of the window and width of the rule panel.
  fx writes them when you resize; they are left out until then.
- `last`: the chain used last, as `[[bulk_rename.last.steps]]` entries.
- `presets`: saved chains, as `[[bulk_rename.presets]]` entries with a `name` and `[[bulk_rename.presets.steps]]`.

Each step has a `rule` table and `enabled` (default `true`).
The `type` of the rule is `replace`, `insert`, `number`, `case` or `extension_case`.

| `type` | Fields |
| --- | --- |
| `replace` | `find`, `replace`, `regex`, `case_sensitive`, `first_only`, `include_ext` |
| `insert` | `text`, `at` (`"start"` or `"end"`) |
| `number` | `mode` (`"start"`, `"end"` or `"replace_name"`), `start`, `step`, `digits`, `separator` |
| `case` | `mode` (`"lower"`, `"upper"`, `"title"` or `"sentence"`), `include_ext` |
| `extension_case` | `mode` (`"lower"` or `"upper"`) |

```toml
[bulk_rename]
order = "date"
restart_per_folder = true

[[bulk_rename.presets]]
name = "Photos by date"

[[bulk_rename.presets.steps]]
enabled = true

[bulk_rename.presets.steps.rule]
type = "replace"
find = ".*"
replace = "{exif.date:YYYY-MM-DD}_{n:000}"
regex = true
case_sensitive = false
first_only = false
include_ext = false

[[bulk_rename.presets.steps]]
enabled = true

[bulk_rename.presets.steps.rule]
type = "extension_case"
mode = "lower"
```

- An invalid preset or last chain is dropped with a log warning, and the rest of the file still loads.
- A preset without a name is dropped.
- Saving a preset under an existing name replaces it.

## Keyboard

![Keyboard page](images/features/settings-keyboard.png)

The Keyboard page lists every command with its shortcuts.
Ctrl+Shift+P, or File > Command palette, opens a list of every command by name.
Typing narrows it, Up and Down select, Enter runs the selected command and Esc closes it.
Commands that do not apply to the current state are shown disabled.
A shortcut can be typed into its field (several separated by commas, such as `ctrl+t, alt+t`); an unreadable one shows an error and the previous one stays active.
**Record** captures the next key combination and replaces the shortcuts of that command, **Clear** removes them, and **Reset** restores the default.
Esc cancels a recording.
A command that shares a shortcut with another one shows a warning; both stay bound, and the more specific modifiers win.
Changes apply at once.

Only changes are stored, in a `[keymap]` table of command id to a list of shortcuts.
An empty list unbinds the command.

```toml
[keymap]
rename = ["f2", "ctrl+r"]
open_settings = []
```

A shortcut is `+`-separated, case-insensitive, with the modifiers `ctrl`, `cmd` (the macOS Command key), `shift` and `alt` and the key last, for example `ctrl+shift+n`, `alt+left`, `f5` or `ctrl+comma`.
Unknown command ids and unreadable shortcuts are ignored and shown in a notice at startup.
Plain keys (no Ctrl, Cmd or Alt) do not fire while a text field has focus.

On macOS the defaults use `cmd` wherever the table says `ctrl`, except for `next_tab` and `prev_tab`.
**Record** captures Command and Control separately, so either can be assigned.

| Command id | Default shortcuts |
| --- | --- |
| `new_tab` | `ctrl+t` |
| `close_tab` | `ctrl+w` |
| `next_tab` | `ctrl+tab` |
| `prev_tab` | `ctrl+shift+tab` |
| `add_tab_to_new_group` | none |
| `refresh` | `f5` |
| `back` | `alt+left`, `backspace` |
| `forward` | `alt+right` |
| `up` | `alt+up` |
| `toggle_bookmark` | `ctrl+d` |
| `move_down` | `down` |
| `move_up` | `up` |
| `move_left` | `left` (Icons view) |
| `move_right` | `right` (Icons view) |
| `open_selected` | `enter` |
| `rename` | `f2` |
| `delete` | `delete` |
| `delete_permanent` | `shift+delete` |
| `select_all` | `ctrl+a` |
| `copy` | `ctrl+c` |
| `cut` | `ctrl+x` |
| `paste` | `ctrl+v` |
| `undo` | `ctrl+z` (not while a text field has the keyboard) |
| `redo` | `ctrl+shift+z`, `ctrl+y` |
| `undo_history` | none |
| `new_folder` | `ctrl+shift+n` |
| `properties` | `alt+enter` |
| `view_details` | `ctrl+1` |
| `view_icons` | `ctrl+2` |
| `toggle_preview` | `f11` |
| `new_window` | `ctrl+n` |
| `open_settings` | `ctrl+comma` |
| `about` | `f1` |
| `exit` | none (Alt+F4 closes the window) |

Menus and tooltips show the first shortcut of each command.

## Context menu

You can add your own entries to the context menu of files and folders, of the empty area of a folder and of the folders in the sidebar.
They appear below the built-in entries, under "Custom actions".
They are offered in local folders only, not on remote servers, portable devices or inside archives.

### Editor

![Context menu page with an entry selected](images/features/settings-context-menu.png)

The Context menu page of the settings window lists the entries of `settings.toml`.
**Add**, **Remove**, **Move up** and **Move down** change the list, and the form below edits the selected entry.
A change is saved as soon as the entry is valid; until then the page says what is wrong and the stored entry stays as it was.
A new entry is stored only once it is complete.
The command has one field per argument, so an argument may be empty or span several lines.
An entry that cannot be read is marked with its reason; it stays in the file until you remove it.
Entries from drop-in files are listed with their file name and cannot be edited.
If `settings.toml` cannot be read when fx saves, fx first copies it to `settings.toml.corrupt`.
**Open settings file** opens `settings.toml` in the system's editor.

### Entries

Each entry is a `[[context_menu]]` table.

| Key | Meaning |
|---|---|
| `label` | Text of the entry. Required. |
| `command` | Program and arguments, one string each. Required. |
| `match` | Where the entry appears, see below. |
| `icon` | `command` (default), `terminal`, `code`, `archive`, `folder`, `globe`, `search`, `copy`, `server` or `database`. An unknown name shows the default. |
| `group` | Name of a submenu to put the entry in. |
| `shell` | `true` runs the command in a shell. Default `false`. |
| `wait` | `true` shows a notice when the command ends with an error. Default `false`. |
| `labels` | Labels by language code, such as `de` or `zh-CN`. They replace `label` in that language. |

A program that cannot be started always shows a notice.

The keys of `match` are all optional.
Every selected item has to fit `kind`, `ext` and `glob`.

| Key | Meaning |
|---|---|
| `kind` | List of `file`, `dir` and `background` (the empty area of a folder). Default: `file` and `dir`. |
| `ext` | List of extensions without the dot, such as `rs` or `tar.gz`. |
| `glob` | Pattern the name has to match. |
| `count` | `one`, `many` or `any` (default): how many items are selected. |
| `os` | List of `linux`, `windows` and `macos`, so that one file can serve several machines. |

Names are matched without case on Windows and macOS.

### Command and placeholders

The command runs in the current folder, without a shell, so names with spaces or quotes arrive unchanged.
The program is a plain name, found through `PATH`, or an absolute path.
It cannot be a placeholder, and the browsed folder never chooses it.

| Placeholder | Value |
|---|---|
| `{path}` | Full path of the item. |
| `{paths}` | All selected paths, one argument each. It must be an argument on its own. |
| `{dir}` | The current folder. |
| `{name}` | Name of the item. |
| `{stem}` | Name without the extension. |

A command with `{path}`, `{name}` or `{stem}` runs once for each selected item.
These three cannot be combined with `{paths}`.
On the empty area of a folder, `{path}` is the current folder.

With `shell = true` the strings of `command` are joined and run by `sh -c`, or `cmd /C` on Windows.
Placeholders are not allowed there, so that a file name never becomes shell code.
The shell runs once and reads `FX_PATH`, `FX_PATHS` (one path per line), `FX_DIR`, `FX_NAME` and `FX_STEM`; `FX_PATH`, `FX_NAME` and `FX_STEM` are those of the first item.
Always quote these variables.
On Windows, shell commands and batch files do not run in network folders (`\\server\share`), because `cmd.exe` cannot work there.

### Drop-in files

Files named `*.toml` in `<config dir>/fx/context-menu.d/` use the same `[[context_menu]]` tables.
They are read in the order of their file names, after `settings.toml`, and fx never writes them.
An entry or file that cannot be read is skipped with a warning; the other entries still work.
fx reads changed files again when one of its windows gains focus.

### Examples

```toml
[[context_menu]]
label = "Open in VS Code"
icon = "code"
group = "Open in"
command = ["code", "{paths}"]

[context_menu.labels]
de = "In VS Code öffnen"

[[context_menu]]
label = "Compress with 7-Zip"
icon = "archive"
command = ["7z", "a", "{dir}/selection.7z", "{paths}"]
wait = true

[[context_menu]]
label = "Git Bash here"
icon = "terminal"
command = ['C:\Program Files\Git\git-bash.exe', "--cd={path}"]
match = { kind = ["dir", "background"], count = "one", os = ["windows"] }

[[context_menu]]
label = "Terminal here"
icon = "terminal"
command = ["gnome-terminal", "--working-directory={path}"]
match = { kind = ["dir", "background"], count = "one", os = ["linux"] }

[[context_menu]]
label = "Terminal here"
icon = "terminal"
command = ["wt", "-d", "{path}"]
match = { kind = ["dir", "background"], count = "one", os = ["windows"] }

[[context_menu]]
label = "Terminal here"
icon = "terminal"
command = ["open", "-a", "Terminal", "{path}"]
match = { kind = ["dir", "background"], count = "one", os = ["macos"] }
```

## Bookmarks and session

- `restore_session` (default `true`): reopen the windows and tabs of the last session on startup.
  A folder given on the command line always wins and opens as a single tab instead.

Bookmarks and the open windows are not settings.
They live in `<config dir>/fx/state.toml`, next to `settings.toml`, and fx rewrites that file itself.
Ctrl+D (`toggle_bookmark`) bookmarks the current folder or removes its bookmark.
The sidebar context menu adds, renames and removes bookmarks.

```toml
recent = ["/home/me/src", "/tmp"]
window_size = [1200, 750]
sidebar_width = 310

[[bookmarks]]
label = "Project"
path = "/home/me/src/project"

[[windows]]
active_tab = 1
size = [900, 600]
tabs = ["/home/me/src", "/mnt/data"]

[[windows.groups]]
name = "Work"
color = "blue"
collapsed = false
first = 0
len = 2

[[saved_groups]]
name = "Holiday"
color = "pink"
tabs = ["/home/me/Pictures"]
```

- `recent` holds the last 20 visited folders, newest first, for the path bar suggestions.
  It is kept also when `restore_session` is off; delete the line while fx is closed to clear it.
- `window_size` is the inner size of the first window and `sidebar_width` the width of the folder sidebar, both in logical points and shared by all windows.
  They are kept also when `restore_session` is off, so fx always reopens as you left it.
  Values below 100 or above 16384 are ignored.
- Each `[[windows]]` entry is one window with its tabs, the index of the active tab and its `size`, which is restored with the session.
- Each `[[windows.groups]]` entry is a tab group of that window: the `len` tabs starting at tab `first` (counted from 0).
  Groups that are empty, out of range or overlap an earlier one are dropped.
- Each `[[saved_groups]]` entry is a saved and closed group with its folders.
  They are kept also when `restore_session` is off.
- `color` is `blue`, `purple`, `cyan`, `orange`, `yellow`, `pink`, `green`, `gray` or `red`; anything else loads as `gray`.
- A folder whose path is not valid UTF-8 cannot be written: it is left out of the file, and "Save and close group" leaves its tab open.
- Saved folders that no longer exist are skipped when restoring.
  fx falls back to the start folder when none is left.
- A bookmark whose folder is missing or unmounted stays in the list and is shown dimmed.
  Clicking it shows a notice instead of navigating.
  fx checks the bookmarks again whenever a window gains focus, so a remounted folder works without a restart.
- Bookmarks are shared by all windows.
- The session is saved shortly after tabs change and when fx exits.
- Two separate fx processes do not coordinate: the last one to write wins.

## Example

```toml
font_family = "Noto Sans"
list_font_size = 14.0
tree_font_size = 12.0
folder_order = "top"
theme = "nord-dark"
language = "system"
conflict_policy = "ask"
copy_workers = 0
verify_copies = false
drag_copy_modifier = "ctrl"

[search]
result_cap = 100000
glob_scope = "name"
case_sensitive = false
warn_root = true
```
