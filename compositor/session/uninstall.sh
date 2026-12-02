#!/usr/bin/env bash
# Remove the Orbit login session and Orbit's files from your account.
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SESSION_DIR=$(cd -- "$(dirname -- "$(readlink -f -- "$0")")" && pwd -P)
# shellcheck source=lib.sh
. "$SESSION_DIR/lib.sh"

usage() {
    cat <<'EOF'
Usage: ./uninstall.sh [--only PARTS] [--purge] [--destdir DIR]

Removes the Orbit login screen entry, ~/.local/share/orbit and the
standalone parts. Only files that Orbit's installer created are removed.
Your COSMIC settings and the normal COSMIC session are not touched.

  --only PARTS   Remove only these parts, comma separated: corners,
                 wallpaper, layout, glass, settings. Use "session" or no
                 --only to remove everything.
  --purge        Also remove Orbit's logs and reports (~/.local/state/orbit).
  --destdir DIR  Remove staged login screen files under DIR instead of /.
EOF
}

PURGE=false DESTDIR=${DESTDIR-} ONLY=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --only)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            ONLY=$2; shift ;;
        --purge) PURGE=true ;;
        --destdir)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            DESTDIR=$2; shift ;;
        -h|--help) usage; exit 0 ;;
        *) printf 'Unknown option: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done
case "$DESTDIR" in
    ''|/*) ;;
    *) echo "--destdir needs an absolute path." >&2; exit 2 ;;
esac

mkdir -p "$ORBIT_STATE"
orbit_start_log "$ORBIT_STATE/uninstall.log"

[ "$(id -u)" -ne 0 ] || orbit_fail ORB-U03 "Don't run the uninstaller as root" \
    "Run it as your normal user; it asks for the administrator password itself when needed." \
    "effective uid is 0"

STANDALONE_LIST="$ORBIT_DATA/standalone-files"
USER_BIN=$HOME/.local/bin
USER_SHARE=${XDG_DATA_HOME:-$HOME/.local/share}

# Files each part puts in Orbit's folder or next to the user's programs.
part_files() {
    case "$1" in
        wallpaper) echo "bin/cosmic-bg bin/orbit-wallpaper" ;;
        corners) echo "bin/orbit-applet-corners share/applications/com.studio72f.OrbitCorners.desktop" ;;
        layout) echo "bin/cosmic-applet-tiling share/applications/com.system76.CosmicAppletTiling.desktop" ;;
        glass) echo "bin/orbit-applet-glass share/applications/com.studio72f.OrbitGlass.desktop" ;;
        settings) echo "bin/orbit-settings share/applications/com.studio72f.OrbitSettings.desktop" ;;
        *) return 1 ;;
    esac
}

# Remove the standalone files the installer listed, or only those of $1.
remove_standalone() {
    [ -f "$STANDALONE_LIST" ] || return 0
    local keep="$STANDALONE_LIST.new" file match
    : >"$keep"
    while IFS= read -r file; do
        [ -n "$file" ] || continue
        match=true
        if [ -n "${1-}" ]; then
            match=false
            case "$1:$(basename -- "$file")" in
                wallpaper:cosmic-bg|wallpaper:orbit-wallpaper) match=true ;;
                corners:orbit-applet-corners|corners:com.studio72f.OrbitCorners*) match=true ;;
            esac
        fi
        # Only files under the home folder, as the installer wrote them.
        case "$file" in "$HOME"/*) ;; *) match=false ;; esac
        if [ "$match" = true ]; then
            rm -f -- "$file"
        else
            printf '%s\n' "$file" >>"$keep"
        fi
    done <"$STANDALONE_LIST"
    mv -f -- "$keep" "$STANDALONE_LIST"
}

if [ -n "$ONLY" ] && [ "$ONLY" != session ]; then
    orbit_owned_file "$ORBIT_DATA/owner" 2>/dev/null || [ ! -e "$ORBIT_DATA" ] || orbit_fail ORB-U01 "Orbit's folder wasn't created by Orbit" \
        "$ORBIT_DATA exists but has no Orbit marker, so it was left alone." \
        "no $ORBIT_OWNER_LINE marker in $ORBIT_DATA/owner"
    for part in ${ONLY//,/ }; do
        files=$(part_files "$part") || orbit_fail ORB-U05 "There's no part called $part" \
            "Pick parts from: corners, wallpaper, layout, glass, settings, or session for everything." \
            "--only $ONLY"
        orbit_step "Removing $part"
        for file in $files; do
            rm -f -- "$ORBIT_PREFIX/$file"
        done
        remove_standalone "$part"
        if [ "$part" = wallpaper ]; then
            rm -rf -- "$USER_SHARE/orbit-wallpaper/shaders"
            [ "${ORBIT_RESTART_WALLPAPER:-1}" = 1 ] && { pkill -u "$(id -u)" -x cosmic-bg 2>/dev/null || true; }
        fi
    done
    echo "Removed:$(printf ' %s' ${ONLY//,/ }). Everything else is unchanged."
    exit 0
fi

if [ "${ORBIT_SESSION-}" = 1 ] && [ -z "$DESTDIR" ]; then
    orbit_fail ORB-U04 "You're logged in to Orbit right now" \
        "Removing Orbit while it's running would break this session. Log out, log in to the normal COSMIC session, and run the uninstaller there." \
        "ORBIT_SESSION=1"
fi

system_files=()
for target in "$DESTDIR$SYSTEM_LAUNCHER" "$DESTDIR$SYSTEM_DESKTOP"; do
    [ -e "$target" ] || [ -L "$target" ] || continue
    orbit_owned_file "$target" || orbit_fail ORB-U01 "A file wasn't installed by Orbit" \
        "$target looks like it belongs to something else, so nothing was removed. Check it and remove it by hand if it's Orbit's." \
        "no $ORBIT_OWNER_LINE marker in $target"
    system_files+=("$target")
done

if [ "${#system_files[@]}" -gt 0 ]; then
    orbit_step "Removing Orbit from the login screen"
    as_root=()
    if [ -z "$DESTDIR" ]; then
        orbit_note "Your administrator password is needed to remove ${system_files[*]}"
        as_root=(sudo --)
    fi
    "${as_root[@]}" rm -f -- "${system_files[@]}" || orbit_fail ORB-U02 "Orbit couldn't be removed from the login screen" \
        "The administrator password was probably cancelled or wrong. Run the uninstaller again to retry." \
        "rm ${system_files[*]} failed"
fi

if [ -e "$ORBIT_DATA" ]; then
    orbit_owned_file "$ORBIT_DATA/owner" || orbit_fail ORB-U01 "Orbit's folder wasn't created by Orbit" \
        "$ORBIT_DATA exists but has no Orbit marker, so it was left alone." \
        "no $ORBIT_OWNER_LINE marker in $ORBIT_DATA/owner"
    remove_standalone
    rm -rf -- "$USER_SHARE/orbit-wallpaper/shaders"
    orbit_step "Removing $ORBIT_DATA"
    rm -rf -- "$ORBIT_DATA" || orbit_fail ORB-U02 "Orbit's files couldn't be removed" \
        "Removing $ORBIT_DATA failed. Check that you own it, then try again." \
        "rm -rf failed"
fi

if [ "$PURGE" = true ]; then
    # The log being written by tee is unlinked here, which is fine on Linux.
    rm -rf -- "$ORBIT_STATE"
    echo "Removed Orbit's logs and reports."
fi

echo "Orbit is uninstalled. The normal COSMIC session is unchanged."
echo "Orbit's tiling_engine setting stays in ~/.config/cosmic; normal COSMIC ignores it."
