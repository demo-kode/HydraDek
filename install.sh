#!/usr/bin/env bash
# Per-user Linux install. Run as the desktop user, inside the GNOME session.
set -euo pipefail
umask 077
command_name=${0##*/}
base=$(cd -- "$(dirname -- "$0")" && pwd)
bin=$HOME/.local/bin
state=${XDG_STATE_HOME:-$HOME/.local/state}/hydradek
keys=org.gnome.Terminal.Legacy.Keybindings:/org/gnome/terminal/legacy/keybindings/
profiles=org.gnome.Terminal.ProfilesList
uuid=0daae87f-8dac-44ca-a0d3-4602b5214c8d
profile=org.gnome.Terminal.Legacy.Profile:/org/gnome/terminal/legacy/profiles:/:$uuid/
fail() { printf 'hdek: %s\n' "$*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }
set_key() {
    gsettings set "$keys" "$1" "$2"
    [[ $(gsettings get "$keys" "$1") == "$2" ]] || fail "Failed to verify GNOME shortcut $1."
}
case ${1:-} in
    '') check=false ;;
    --check) check=true ;;
    --restore-keys)
        [[ $# == 2 && -f $2 ]] || fail 'Use --restore-keys PATH_TO_BACKUP.'
        while IFS=$'\t' read -r key old applied; do
            [[ $key =~ ^[a-z][a-z0-9-]*$ && -n $old && -n $applied ]] || fail 'Invalid shortcut backup.'
            if [[ $(gsettings get "$keys" "$key") == "$applied" ]]; then
                set_key "$key" "$old"
                echo "Restored $key"
            else
                echo "Left changed shortcut $key alone"
            fi
        done < "$2"
        exit 0 ;;
    *) fail "Usage: $command_name [--check | --restore-keys PATH_TO_BACKUP]" ;;
esac

source_bin=$base/hdek
[[ -x $source_bin ]] || source_bin=${CARGO_TARGET_DIR:-$base/target}/release/hdek
if ! $check; then
    [[ -x $source_bin ]] || fail 'Install HydraDek or build the release first.'
    "$source_bin" --version
fi

# Match the exact backend selected by src/clipboard/linux.rs.
if [[ -n ${WAYLAND_DISPLAY:-} ]]; then
    helper=wl-paste
    writer=wl-copy
    package=wl-clipboard
elif [[ -n ${DISPLAY:-} ]]; then
    helper=xclip
    writer=xclip
    package=xclip
else
    fail 'Run setup from a GNOME desktop session with Wayland or X11.'
fi
if ! have "$helper" || ! have "$writer"; then
    echo "Clipboard support needs $package."
    if $check || [[ ! -t 0 ]]; then fail "Install $package and rerun setup."; fi
    if have apt-get; then manager=(apt-get install)
    elif have dnf; then manager=(dnf install)
    elif have pacman; then manager=(pacman -S --needed)
    elif have zypper; then manager=(zypper install)
    else fail "Install $package with your package manager and rerun setup."; fi
    if (( EUID != 0 )); then
        have sudo || fail "Install $package with your package manager and rerun setup."
        manager=(sudo "${manager[@]}")
    fi
    read -r -p "Run ${manager[*]} $package? [y/N] " answer
    [[ $answer == [Yy] || $answer == [Yy][Ee][Ss] ]] || fail "Setup stopped. Install $package to continue."
    "${manager[@]}" "$package"
    have "$helper" || fail "$helper is still missing."
    have "$writer" || fail "$writer is still missing."
fi
echo "Clipboard helper found: $helper"

# These shortcuts apply to every GNOME Terminal profile. Leave every other
# binding intact. Never evaluate a GSettings value as shell code.
normalize() {
    local value=${1,,}
    value=${value//\'/}
    value=${value//<primary>/<control>}
    value=${value//<ctrl>/<control>}
    value=${value//<mod1>/<alt>}
    printf '%s' "$value"
}
terminal=false
if have gnome-terminal || [[ -n ${GNOME_TERMINAL_SCREEN:-} ]]; then
    terminal=true
    have gsettings || fail 'GNOME Terminal setup requires gsettings.'
    bindings=$(gsettings list-recursively "$keys") || fail 'Cannot inspect GNOME Terminal shortcuts.'
    [[ -n $bindings ]] || fail 'No GNOME Terminal shortcut settings found.'
    list=$(gsettings get "$profiles" list)
    # Special case the typed empty GVariant array. Only append our UUID.
    [[ $list != '@as []' ]] || list='[]'
    [[ $list == \[*\] ]] || fail 'Unrecognized GNOME profile list.'
    backup=
    conflicts=false
    used=
    while read -r schema key value; do
        used+=" $(normalize "$value") "
    done <<< "$bindings"
    while read -r schema key value; do
        case $(normalize "$value") in
            '<control>v'|'<alt>return'|'<alt>enter'|'<alt>kp_enter') ;;
            *) continue ;;
        esac
        conflicts=true
        replacement="'disabled'"
        if [[ $key == paste && $used != *' <control><shift>v '* && $used != *' <shift><control>v '* ]]; then
            replacement="'<Control><Shift>v'"
        elif [[ $key == full-screen && $used != *' f11 '* ]]; then
            replacement="'F11'"
        fi
        echo "GNOME Terminal shortcut $key: $value -> $replacement (all profiles)"
        if $check; then continue; fi
        if [[ -z $backup ]]; then
            mkdir -p "$state"
            backup=$(mktemp "$state/terminal-keys.XXXXXXXX")
            echo "Shortcut backup: $backup"
        fi
        [[ $(gsettings get "$keys" "$key") == "$value" ]] || fail 'Shortcuts changed during setup. Retry.'
        printf '%s\t%s\t%s\n' "$key" "$value" "$replacement" >> "$backup"
        set_key "$key" "$replacement"
    done <<< "$bindings"

    # Keep the existing profile UUID, font and any custom colors on upgrade.
    if [[ $list == *"'$uuid'"* && $(gsettings get "$profile" visible-name) == "'cdesk-contrast'" ]]; then
        if $check; then fail "Run $command_name to update the old terminal profile."; fi
        gsettings set "$profile" visible-name "'HydraDek-contrast'"
    fi
    if [[ $list != *"'$uuid'"* ]]; then
        if $check; then fail "Missing HydraDek-contrast profile. Run $command_name."; fi
        # Set profile values before making it visible. Never change the default.
        gsettings set "$profile" visible-name "'HydraDek-contrast'"
        gsettings set "$profile" use-system-font false
        gsettings set "$profile" font "'Departure Mono 14'"
        gsettings set "$profile" cursor-shape "'block'"
        gsettings set "$profile" use-theme-colors false
        gsettings set "$profile" background-color "'#05120E'"
        gsettings set "$profile" foreground-color "'#C4FFD6'"
        next="['$uuid']"
        if [[ $list != '[]' ]]; then next="${list%]}, '$uuid']"; fi
        current=$(gsettings get "$profiles" list)
        [[ $current == "$list" || ( $current == '@as []' && $list == '[]' ) ]] || fail 'Profiles changed during setup. Retry.'
        gsettings set "$profiles" list "$next"
        [[ $(gsettings get "$profiles" list) == *"'$uuid'"* ]] || fail 'Profile creation failed.'
    fi
    if $check && $conflicts; then fail "Run $command_name to repair shortcut conflicts."; fi
    echo 'GNOME Terminal ready. Ctrl+V and Alt+Enter are free.'
elif have kgx; then
    echo 'GNOME Console uses compatible shortcuts. Keeping its existing appearance.'
else
    fail 'Cannot identify GNOME Terminal or GNOME Console. You can still start hdek in the current terminal.'
fi
# APT owns the installed files and fonts. Only configure this desktop user.
if $check || [[ $command_name == hdek-setup ]]; then exit 0; fi

mkdir -p "$bin"
if [[ -d $base/fonts ]]; then
    font_dir=${XDG_DATA_HOME:-$HOME/.local/share}/fonts/hydradek
    mkdir -p "$font_dir"
    cp -- "$base"/fonts/* "$font_dir/"
    if have fc-cache; then fc-cache "$font_dir"; fi
fi
# Stage in the destination directory so upgrades work while a board is open.
stage=$(mktemp -d "$bin/.hydradek-install.XXXXXXXX")
cleanup() {
    rm -f -- "$stage/hdek" "$stage/hdek-gnome" "$stage/hdek-voice"
    rmdir -- "$stage"
}
trap cleanup EXIT
publish() {
    local name=$1
    if cmp -s "$stage/$name" "$bin/$name"; then return; fi
    [[ ! -d $bin/$name ]] || fail "Unexpected directory at $bin/$name."
    chmod 755 "$stage/$name"
    mv --backup=numbered -T -- "$stage/$name" "$bin/$name"
}
cp -- "$source_bin" "$stage/hdek"
publish hdek
if [[ -f $(dirname -- "$source_bin")/hdek-voice ]]; then
    cp -- "$(dirname -- "$source_bin")/hdek-voice" "$stage/hdek-voice"
    publish hdek-voice
fi
if $terminal; then
    cat > "$stage/hdek-gnome" <<'LAUNCH'
#!/bin/sh
exec gnome-terminal --profile=HydraDek-contrast --maximize --working-directory="$PWD" -- env HYDRADEK_GNOME_PROFILE=1 "$HOME/.local/bin/hdek" "$@"
LAUNCH
    publish hdek-gnome
    echo "Use $bin/hdek-gnome for the dedicated profile."
fi
echo "Installed $bin/hdek."
echo 'From your work folder, run ~/.local/bin/hdek and choose Codex or Claude Code.'
echo 'Your CLI settings are shared across workspaces.'
