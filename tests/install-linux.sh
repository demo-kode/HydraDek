#!/usr/bin/env bash
# Exercise both desktop backends with isolated commands and an empty user home.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d)
export HOME="$tmp/test home" XDG_STATE_HOME="$tmp/state" FAKE="$tmp/fake"
export XDG_DATA_HOME="$tmp/data"
export WAYLAND_DISPLAY=wayland-0
unset GNOME_TERMINAL_SCREEN DISPLAY
mkdir -p "$HOME" "$FAKE" "$tmp/tools" "$tmp/gnome"
cp "$root/install.sh" "$tmp"
mkdir "$tmp/fonts"
printf 'font fixture' > "$tmp/fonts/example.ttf"
cd "$tmp"
for tool in bash cat chmod cmp cp dirname mkdir mktemp mv rm rmdir; do
    printf '#!/bin/sh\nexec "%s" "$@"\n' "$(command -v "$tool")" > "tools/$tool"
    chmod +x "tools/$tool"
done
cat > hdek <<'EOF'
#!/bin/sh
echo 'hdek fixture'
EOF
cat > gnome/gnome-terminal <<'EOF'
#!/bin/sh
printf '%s\n' "$@" > "$FAKE/launch"
EOF
cat > tools/gsettings <<'EOF'
#!/bin/bash
set -eu
case $1 in
  list-recursively)
    [[ $2 = org.gnome.Terminal.Legacy.Keybindings:/org/gnome/terminal/legacy/keybindings/ ]]
    for key in paste full-screen copy; do
      printf '%s %s %s\n' "$2" "$key" "$(<"$FAKE/$key")"
    done ;;
  get) cat "$FAKE/$3" ;;
  set)
    printf '%s\n' "$4" > "$FAKE/$3"
    echo "$3" >> "$FAKE/log" ;;
  *) exit 2 ;;
esac
EOF
cp hdek tools/wl-paste
cp hdek hdek-voice
cp hdek tools/wl-copy
cp hdek tools/kgx
chmod +x hdek tools/gsettings tools/wl-paste tools/wl-copy tools/kgx gnome/gnome-terminal
echo "'<Primary>v'" > fake/paste
echo "'<Alt>Return'" > fake/full-screen
echo "'<Control><Shift>c'" > fake/copy
echo "['original']" > fake/list
export PATH="$tmp/tools:$tmp/gnome"
if bash install.sh --check; then exit 1; fi
[[ ! -e fake/log && ! -e $HOME/.local/bin/hdek ]]
cp install.sh hdek-setup
bash hdek-setup
bash hdek-setup --check
[[ ! -e $HOME/.local/bin/hdek && ! -e $XDG_DATA_HOME/fonts/hydradek ]]
bash install.sh
[[ -x $HOME/.local/bin/hdek-voice ]]
cmp -s fonts/example.ttf "$XDG_DATA_HOME/fonts/hydradek/example.ttf"
[[ $(<fake/font) == "'Departure Mono 14'" ]]
cmp -s hdek-voice "$HOME/.local/bin/hdek-voice"
bash install.sh --check
[[ $(<fake/paste) == "'<Control><Shift>v'" && $(<fake/full-screen) == "'F11'" ]]
[[ $(<fake/list) == "['original', '"* && $(<fake/visible-name) == "'HydraDek-contrast'" ]]
[[ $(<fake/copy) == "'<Control><Shift>c'" && ! -e fake/default ]]
before=$(<fake/log)
bash install.sh
[[ $(<fake/log) == "$before" ]]
echo "'cdesk-contrast'" > fake/visible-name
echo "'Custom 12'" > fake/font
bash install.sh
[[ $(<fake/visible-name) == "'HydraDek-contrast'" && $(<fake/font) == "'Custom 12'" ]]
mkdir "launch folder"
(cd "launch folder" && "$HOME/.local/bin/hdek-gnome" --workspace "/repo with spaces")
[[ $(<fake/launch) == *"--profile=HydraDek-contrast"* && $(<fake/launch) == *"/repo with spaces" ]]
[[ $(<fake/launch) == *"--working-directory=$PWD/launch folder"* ]]
[[ $(<fake/launch) == *"HYDRADEK_GNOME_PROFILE=1"* ]]
backups=("$XDG_STATE_HOME"/hydradek/terminal-keys.*)
[[ ${#backups[@]} == 1 ]]
echo "'F12'" > fake/full-screen
bash install.sh --restore-keys "${backups[0]}"
[[ $(<fake/paste) == "'<Primary>v'" && $(<fake/full-screen) == "'F12'" ]]
export PATH="$tmp/tools" DISPLAY=:0
unset WAYLAND_DISPLAY
if bash install.sh --check; then exit 1; fi
cp hdek tools/xclip
chmod +x tools/xclip
before=$(<fake/log)
bash install.sh
bash install.sh --check
[[ $(<fake/log) == "$before" ]]
echo 'GNOME Terminal, Console, shortcut restore, clipboard selection and reinstall passed.'
