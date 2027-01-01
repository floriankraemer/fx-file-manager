#!/bin/bash
# Drives fx-gui on a virtual X server and crops one picture per feature into OUT.
# Runs only inside the throwaway container of `make screenshots`: it deletes and
# rebuilds $HOME for every picture.
set -euo pipefail

out=${1:?usage: capture.sh OUT}
here=$(cd "$(dirname "$0")" && pwd)
export DISPLAY=:99
pid=

pause() { sleep "${1:-0.6}"; }
key() { xdotool key --delay 80 "$@"; pause; }
text() { xdotool type --delay 60 "$1"; pause; }
move() { xdotool mousemove "$1" "$2"; pause 0.2; }
click() { move "$1" "$2"; xdotool click "${3:-1}"; pause; }
window() { xdotool search --name "$1" | tail -1; }
# palette NAME: runs a command through the command palette.
palette() { key ctrl+shift+p; text "$1"; key Return; }

# start DIR [SETTINGS_LINE...]: a fresh home, fresh settings, one fx window.
start() {
	local dir=$1
	shift
	stop
	find "$HOME" -mindepth 1 -delete
	"$here/fixtures.sh" "$HOME"
	cp "$here/state.toml" "$HOME/.config/fx/state.toml"
	cp "$here/servers.toml" "$HOME/.config/fx/servers.toml"
	printf '%s\n' 'restore_session = false' "$@" \
		>"$HOME/.config/fx/settings.toml"
	fx-gui "$dir" >/tmp/fx.log 2>&1 &
	pid=$!
	xdotool search --sync --name '^fx' >/dev/null
	pause 1.5
	xdotool windowfocus "$(window '^fx')"
	move 900 600
}

stop() {
	[[ -n "$pid" ]] || return 0
	kill "$pid" 2>/dev/null || true
	wait "$pid" 2>/dev/null || true
	pid=
}

# shot NAME [WIDTHxHEIGHT+X+Y]: the screen, cropped. Default is the main window.
shot() {
	pause
	import -window root -crop "${2:-1200x750+0+0}" +repage -strip "$out/$1.png"
}

# window_shot NAME TITLE: one native window, such as Settings.
window_shot() {
	pause
	import -window "$(window "$2")" -strip "$out/$1.png"
}

browsing() {
	start "$HOME"
	shot overview
	key ctrl+t
	click 80 260
	key ctrl+t
	click 80 304
	shot tabs 520x124+0+0
	start "$HOME/Projects/website/assets"
	shot breadcrumbs 700x44+0+82
	click 600 104
	shot path-edit 700x350+0+82
	start "$HOME"
	click 22 260
	pause
	shot sidebar 240x520+0+166
	start "$HOME"
	shot sidebar-servers 240x340+0+362
}

network() {
	start "$HOME"
	click 213 447
	pause 1
	shot connect-dialog
	start "$HOME"
	key ctrl+t
	click 45 61 3
	shot tab-menu 420x240+0+41
}

archives() {
	start "$HOME/Downloads"
	xdotool mousemove 330 273 click --repeat 2 --delay 80 1
	pause 1
	shot archive-browse 1200x312+0+0
}

bulk_rename() {
	start "$HOME/Pictures/Holiday" \
		'[[bulk_rename.last.steps]]' 'enabled = true' \
		'[bulk_rename.last.steps.rule]' 'type = "insert"' 'text = "Holiday-"' 'at = "start"' \
		'[[bulk_rename.last.steps]]' 'enabled = true' \
		'[bulk_rename.last.steps.rule]' 'type = "number"' 'mode = "end"' 'start = 1' 'step = 1' 'digits = 3' 'separator = "_"' \
		'[[bulk_rename.last.steps]]' 'enabled = true' \
		'[bulk_rename.last.steps.rule]' 'type = "extension_case"' 'mode = "upper"'
	click 330 225
	key ctrl+a
	key F2
	pause 1.5
	shot bulk-rename
}

listing() {
	start "$HOME/Documents"
	shot columns 960x240+240+166
	click 376 141
	shot sort-menu 420x330+240+124
	start "$HOME/Projects/website"
	click 1090 104
	text "s"
	shot filter 1200x230+0+82
	start "$HOME/Documents"
	click 900 600
	text "inv"
	shot type-to-select 960x240+240+166
	start "$HOME" 'show_hidden = true'
	shot hidden-files 960x300+240+166
	start "$HOME/Documents" 'density = "comfortable"'
	shot density-comfortable 960x300+240+166
}

menus() {
	start "$HOME/Documents"
	click 34 19
	shot menu-file 320x300+0+0
	start "$HOME/Documents"
	click 149 19
	shot menu-view 360x260+0+0
	start "$HOME/Documents"
	click 330 297 3
	shot context-menu 520x500+240+186
	start "$HOME/Documents"
	key ctrl+shift+p
	shot command-palette 520x470+340+130
}

file_operations() {
	start "$HOME/Documents"
	key ctrl+shift+n
	text "Archive"
	shot new-folder 440x160+380+295
	start "$HOME/Documents"
	click 330 273
	key F2
	shot rename 440x160+380+295
	start "$HOME/Documents"
	click 330 273
	key Delete
	shot delete-confirm 440x120+380+318
	conflicts
	transfer
	drag_and_drop
}

conflicts() {
	start "$HOME/Documents"
	click 330 273
	palette Copy
	xdotool mousemove 330 249 click --repeat 2 --delay 80 1
	pause
	palette Paste
	shot conflict 440x270+380+242
}

transfer() {
	start "$HOME/Downloads"
	# Enough small files that the copy is still running when the picture is taken.
	mkdir "$HOME/Downloads/camera-roll"
	head -c 4096 /dev/urandom >/tmp/seed
	(cd "$HOME/Downloads/camera-roll" &&
		seq -f 'IMG_%06g.jpg' 100000 | xargs -n 500 sh -c 'tee "$@" </tmp/seed >/dev/null' sh)
	key F5
	pause 2
	click 330 225
	palette Copy
	click 80 304
	palette Paste
	shot transfer 1200x170+0+580
}

drag_and_drop() {
	start "$HOME/Documents"
	move 330 273
	xdotool mousedown 1
	move 340 263
	move 300 225
	shot drag-and-drop 520x240+0+166
	xdotool mouseup 1
}

searching() {
	start "$HOME"
	key ctrl+f
	text "re"
	pause 1
	shot search 1200x290+0+81
	start "$HOME/Projects"
	key ctrl+f
	text "*.rs"
	pause 1
	shot search-wildcard 1200x234+0+81
	start "$HOME"
	key ctrl+f
	text "unicorn"
	pause 1
	shot search-no-matches 1200x402+0+81
	unreadable_folders
	start /
	key ctrl+f
	text "demo"
	shot search-root-notice 440x190+380+300
}

unreadable_folders() {
	start "$HOME/Projects"
	mkdir "$HOME/Projects/private"
	chmod 000 "$HOME/Projects/private"
	key ctrl+f
	text "rs"
	pause 1
	click 345 722
	shot search-unreadable 1200x330+0+0
	chmod 700 "$HOME/Projects/private"
}

settings() {
	local names=(general appearance fonts listing behavior copy-and-move search servers keyboard)
	local i
	start "$HOME" \
		'[[context_menu]]' 'label = "Open in VS Code"' 'icon = "code"' 'group = "Open in"' 'command = ["code", "{paths}"]' \
		'[[context_menu]]' 'label = "Terminal here"' 'icon = "terminal"' 'command = ["gnome-terminal", "--working-directory={dir}"]'
	key ctrl+comma
	xdotool search --sync --name '^Settings' >/dev/null
	pause 1
	for i in "${!names[@]}"; do
		xdotool mousemove --window "$(window '^Settings')" 90 $((76 + i * 34)) click 1
		window_shot "settings-${names[$i]}" '^Settings'
	done
	xdotool mousemove --window "$(window '^Settings')" 90 382 click 1
	pause
	xdotool mousemove --window "$(window '^Settings')" 276 95 click 1
	window_shot settings-context-menu '^Settings'
}

THEMES=(
	nord-dark nord-light solarized-dark solarized-light dracula gruvbox-dark gruvbox-light
	high-contrast vscode-dark vscode-light one-dark one-light github-dark github-light
	monokai tokyo-night catppuccin-mocha catppuccin-latte night-owl cobalt2 synthwave-84
	palenight ayu-mirage rose-pine rose-pine-dawn everforest-dark kanagawa
)

# A window of its own, one picture per tab; the tab strip sits at the top.
properties() {
	local names=(general permissions sharing)
	local xs=(47 137 215)
	local i
	start "$HOME/Documents"
	click 330 249
	key alt+Return
	xdotool search --sync --name 'Properties' >/dev/null
	pause 2
	for i in "${!names[@]}"; do
		xdotool mousemove --window "$(window 'Properties')" "${xs[$i]}" 24 click 1
		window_shot "properties-${names[$i]}" 'Properties'
	done
	start "$HOME/Documents"
	click 330 273
	move 330 297
	xdotool keydown ctrl click 1 keyup ctrl
	key alt+Return
	xdotool search --sync --name 'Properties' >/dev/null
	pause 2
	window_shot properties-several 'Properties'
}

# The Icons view and the preview pane next to the Details list.
views() {
	start "$HOME/Documents"
	key ctrl+2
	shot icons-view 960x300+240+128
	start "$HOME/Documents/Notes" 'show_preview = true'
	click 330 225
	shot preview-pane
}

# A folder with an entry that cannot be read: the General tab lists it.
properties_unreadable() {
	start "$HOME"
	mkdir "$HOME/Projects/private"
	chmod 000 "$HOME/Projects/private"
	click 900 600
	text "Proj"
	key alt+Return
	xdotool search --sync --name 'Properties' >/dev/null
	pause 2
	xdotool windowsize "$(window 'Properties')" 820 600
	move 1500 900
	pause 1
	window_shot properties-unreadable 'Properties'
	chmod 700 "$HOME/Projects/private"
}

appearance() {
	local theme
	for theme in "${THEMES[@]}"; do
		start "$HOME/Documents" "theme = \"$theme\""
		click 330 273
		shot "theme-$theme" 640x300+0+166
	done
	start "$HOME" 'language = "de"'
	shot language 1200x390+0+0
	start "$HOME"
	key F1
	xdotool search --sync --name '^About' >/dev/null
	pause 1
	window_shot about '^About'
}

mkdir -p "$out"
Xvfb :99 -screen 0 1600x1000x24 >/tmp/x.log 2>&1 &
xpid=$!
trap 'stop; kill $xpid 2>/dev/null || true' EXIT
pause 1
for section in ${SECTIONS:-browsing network archives bulk_rename listing menus file_operations searching settings properties properties_unreadable views appearance}; do
	"$section"
done
