#!/usr/bin/env bash
# Build Orbit and install it as an extra login session next to normal COSMIC.
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SESSION_DIR=$(cd -- "$(dirname -- "$(readlink -f -- "$0")")" && pwd -P)
COMP_ROOT=$(dirname -- "$SESSION_DIR")
# shellcheck source=lib.sh
. "$SESSION_DIR/lib.sh"

usage() {
    cat <<'EOF'
Usage: ./install.sh [options]

Builds Orbit, copies it into ~/.local/share/orbit, and adds an "Orbit"
entry to the login screen. Your normal COSMIC session is not changed.

Options:
  --only PARTS      Install only these parts, comma separated (see --list).
                    Parts already installed stay as they are.
  --list            List the parts and exit.
  --build-only      Build and install for your account, but don't add the
                    login screen entry (no administrator password needed).
  --no-build        Install binaries that are already built.
  --debug           Use debug builds (faster to compile, slower to run).
  --no-applet       Skip the panel applets and Orbit Settings.
  --destdir DIR     Put the login screen files under DIR instead of /. For
                    testing; DIR must be an absolute path.
  -h, --help        Show this help.

Environment:
  ORBIT_APPLETS_DIR    Folder with Orbit's applets (default: ../applets).
  ORBIT_WALLPAPER_DIR  Folder with the wallpaper service (default: ../wallpaper).
EOF
}

# Parts. Orbit-only parts need Orbit's compositor; standalone parts also
# work in a normal COSMIC session.
ALL_PARTS="session layout glass settings corners wallpaper"
list_parts() {
    cat <<'EOF'
Orbit parts (they need Orbit's compositor):
  session    The Orbit compositor and its login screen entry
  layout     Window Layout panel applet with the Scrolling button
  glass      Liquid Glass panel applet: opacity, blur and glass per app
  settings   Orbit Settings, every Orbit setting in one window

Standalone parts (they also work in normal COSMIC):
  corners    Corners panel applet: corner radius for the dock, panel and theme
  wallpaper  Live wallpapers: shaders and videos playing behind your windows
EOF
}

BUILD=true PROFILE=release APPLET=true SYSTEM=true DESTDIR=${DESTDIR-} ONLY=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --only)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            ONLY=$2; shift ;;
        --list) list_parts; exit 0 ;;
        --build-only) SYSTEM=false ;;
        --no-build) BUILD=false ;;
        --debug) PROFILE=debug ;;
        --no-applet) APPLET=false ;;
        --destdir)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            DESTDIR=$2; shift ;;
        -h|--help) usage; exit 0 ;;
        *) printf 'Unknown option: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

mkdir -p "$ORBIT_STATE"
orbit_start_log "$ORBIT_STATE/install.log"
orbit_note "Orbit install log: $ORBIT_LOG"

# --- Preflight -----------------------------------------------------------

[ "$(id -u)" -ne 0 ] || orbit_fail ORB-I10 "Don't run the installer as root" \
    "Orbit installs into your own account and asks for the administrator password only when it adds the login screen entry. Run it again as your normal user, without sudo." \
    "effective uid is 0"

case "$DESTDIR" in
    ''|/*) ;;
    *) orbit_fail ORB-I11 "The staging folder isn't valid" \
        "--destdir needs an absolute path, such as /tmp/orbit-stage." \
        "DESTDIR=$DESTDIR" ;;
esac

PARTS=$ALL_PARTS
if [ -n "$ONLY" ]; then
    PARTS=
    for part in ${ONLY//,/ }; do
        case " $ALL_PARTS " in
            *" $part "*) PARTS="$PARTS $part" ;;
            *) orbit_fail ORB-I14 "There's no part called $part" \
                "Pick parts from this list: $ALL_PARTS. Run ./install.sh --list to see what each one is." \
                "--only $ONLY" ;;
        esac
    done
fi
if [ "$APPLET" = false ]; then
    PARTS=$(printf '%s\n' $PARTS | grep -vxE 'layout|glass|settings|corners' | tr '\n' ' ')
fi
wants() { case " $PARTS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
WANT_SESSION=false; wants session && WANT_SESSION=true
WANT_ORBIT_PARTS=false
for part in layout glass settings; do wants "$part" && WANT_ORBIT_PARTS=true; done
# Standalone parts go into Orbit's folder when Orbit is (being) installed,
# and next to the user's own programs otherwise.
STANDALONE=true
if [ "$WANT_SESSION" = true ] || [ -x "$ORBIT_PREFIX/bin/cosmic-comp" ]; then
    STANDALONE=false
fi
[ "$WANT_SESSION" = true ] || SYSTEM=false
orbit_note "Installing:$(printf ' %s' $PARTS)"

if [ "$WANT_ORBIT_PARTS" = true ] && [ "$STANDALONE" = true ]; then
    orbit_warn ORB-W03 "These parts only work inside Orbit" \
        "Orbit's compositor isn't installed, so the layout, glass and settings parts have nothing to talk to. They're installed anyway and start working once you install the session part."
fi

if [ "$BUILD" = true ]; then
    command -v cargo >/dev/null 2>&1 || orbit_fail ORB-I01 "Rust isn't installed" \
        "Orbit is built from source and needs the Rust toolchain. On Arch-based systems install it with: sudo pacman -S rust. Then run this installer again." \
        "cargo not found in PATH"
fi

if [ "$WANT_SESSION" = true ] && [ "$SYSTEM" = true ] && [ -z "$DESTDIR" ] && [ ! -x /usr/bin/start-cosmic ]; then
    orbit_fail ORB-I02 "COSMIC isn't installed" \
        "Orbit runs inside the COSMIC desktop and replaces only its window manager. Install COSMIC first (on Arch-based systems: sudo pacman -S cosmic), then run this installer again." \
        "/usr/bin/start-cosmic is missing"
fi

# The COSMIC release Orbit is based on is kept in a file, because the
# upstream epoch tags of the compositor and the applets point at different
# commits and can't both live in this repository.
ORBIT_EPOCH=unknown
[ -r "$COMP_ROOT/../COSMIC_EPOCH" ] && ORBIT_EPOCH=$(tr -d '[:space:]' <"$COMP_ROOT/../COSMIC_EPOCH")
[ -n "$ORBIT_EPOCH" ] || ORBIT_EPOCH=unknown
orbit_commit=$(git -C "$COMP_ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)
git -C "$COMP_ROOT" diff --quiet HEAD -- 2>/dev/null || orbit_commit="$orbit_commit-dirty"
ORBIT_DESCRIBE="$ORBIT_EPOCH-g$orbit_commit"
SYSTEM_COSMIC=
if command -v pacman >/dev/null 2>&1; then
    SYSTEM_COSMIC=$(pacman -Q cosmic-session 2>/dev/null | awk '{print $2}' | sed -E 's/^[0-9]+://; s/-[^-]+$//') || true
elif command -v dpkg-query >/dev/null 2>&1; then
    SYSTEM_COSMIC=$(dpkg-query -W -f='${Version}' cosmic-session 2>/dev/null | sed -E 's/^[0-9]+://; s/[~+-].*$//') || true
fi
if [ -n "$SYSTEM_COSMIC" ] && [ "$ORBIT_EPOCH" != unknown ] && [ "epoch-$SYSTEM_COSMIC" != "$ORBIT_EPOCH" ]; then
    orbit_warn ORB-W01 "Orbit and your COSMIC are different versions" \
        "Your COSMIC is $SYSTEM_COSMIC and this Orbit checkout is based on ${ORBIT_EPOCH#epoch-}. The panel, settings or login can misbehave when they don't match. If anything goes wrong, pick the normal COSMIC session at the login screen."
fi

APPLETS_DIR=${ORBIT_APPLETS_DIR:-$(dirname -- "$COMP_ROOT")/applets}
WALLPAPER_DIR=${ORBIT_WALLPAPER_DIR:-$(dirname -- "$COMP_ROOT")/wallpaper}
APPLET=false
for part in layout glass settings corners; do wants "$part" && APPLET=true; done
if [ "$APPLET" = true ] && [ ! -f "$APPLETS_DIR/cosmic-applet-tiling/Cargo.toml" ]; then
    orbit_warn ORB-W02 "Window Layout applet not found" \
        "Couldn't find Orbit's applets at $APPLETS_DIR, so the panel keeps COSMIC's own layout applet, which has no Scrolling button. Keyboard shortcuts still work. Set ORBIT_APPLETS_DIR to use a different folder."
    APPLET=false
fi
WALLPAPER=false
wants wallpaper && [ -f "$WALLPAPER_DIR/Cargo.toml" ] && WALLPAPER=true

# --- Build ---------------------------------------------------------------

profile_flag=()
[ "$PROFILE" = release ] && profile_flag=(--release)

COMP_BIN="$COMP_ROOT/target/$PROFILE/cosmic-comp"
APPLET_BIN="$APPLETS_DIR/target/$PROFILE/cosmic-applet-tiling"
# Optional: older orbit-applets checkouts don't have the Dock Corners applet.
CORNERS_SRC="$APPLETS_DIR/orbit-applet-corners"
CORNERS_BIN="$APPLETS_DIR/target/$PROFILE/orbit-applet-corners"
applet_packages=()
wants layout && applet_packages+=(-p cosmic-applet-tiling)
wants corners && [ -f "$CORNERS_SRC/Cargo.toml" ] && applet_packages+=(-p orbit-applet-corners)
# Optional too: checkouts from before the Liquid Glass applet.
GLASS_SRC="$APPLETS_DIR/orbit-applet-glass"
GLASS_BIN="$APPLETS_DIR/target/$PROFILE/orbit-applet-glass"
wants glass && [ -f "$GLASS_SRC/Cargo.toml" ] && applet_packages+=(-p orbit-applet-glass)
# Optional too: checkouts from before Orbit Settings.
SETTINGS_SRC="$APPLETS_DIR/orbit-settings"
SETTINGS_BIN="$APPLETS_DIR/target/$PROFILE/orbit-settings"
wants settings && [ -f "$SETTINGS_SRC/Cargo.toml" ] && applet_packages+=(-p orbit-settings)
[ "${#applet_packages[@]}" -gt 0 ] || APPLET=false
WALLPAPER_BIN="$WALLPAPER_DIR/target/$PROFILE/cosmic-bg"
WALLPAPER_CLI="$WALLPAPER_DIR/target/$PROFILE/orbit-wallpaper"

# rustup picks the Rust version from the folder it runs in, and each project
# pins its own, so build from inside that project.
build_in() { # folder, cargo build arguments
    (cd -- "$1" && shift && cargo build --locked "${profile_flag[@]}" "$@")
}

if [ "$BUILD" = true ]; then
  if [ "$WANT_SESSION" = true ]; then
    orbit_step "Building the Orbit compositor ($PROFILE)"
    [ "$PROFILE" = release ] && orbit_note "The first release build can take 10 minutes or more."
    build_in "$COMP_ROOT" \
        || orbit_fail ORB-I04 "The compositor didn't build" \
            "Compiling Orbit's compositor failed. Make sure the build libraries are installed (on Arch-based systems: sudo pacman -S --needed base-devel libinput libxkbcommon mesa libdisplay-info seatd pixman), then try again. The compiler output above says which part failed." \
            "cargo build exited with status $? (profile $PROFILE)"
  fi
    if [ "$APPLET" = true ]; then
        orbit_step "Building the panel applets ($PROFILE)"
        # The applets take cosmic-comp-config from ../compositor by path, so
        # they always agree with the compositor being installed.
        applet_status=0
        build_in "$APPLETS_DIR" \
            "${applet_packages[@]}" || applet_status=$?
        [ "$applet_status" -eq 0 ] || orbit_fail ORB-I05 "The Window Layout applet didn't build" \
            "Compiling the panel applets failed. You can install without them using --no-applet; the panel then keeps COSMIC's own layout applet." \
            "cargo build ${applet_packages[*]} exited with status $applet_status (profile $PROFILE)"
    fi
    if [ "$WALLPAPER" = true ]; then
        orbit_step "Building the wallpaper service ($PROFILE)"
        wallpaper_status=0
        build_in "$WALLPAPER_DIR" || wallpaper_status=$?
        [ "$wallpaper_status" -eq 0 ] || orbit_fail ORB-I13 "The wallpaper service didn't build" \
            "Compiling the live wallpaper service failed. It needs the EGL, Wayland and dav1d development files (on Arch-based systems: sudo pacman -S --needed mesa wayland dav1d). You can leave it out with --only and the other parts." \
            "cargo build exited with status $wallpaper_status (profile $PROFILE)"
    fi
fi

if [ "$WANT_SESSION" = true ] && [ ! -x "$COMP_BIN" ]; then
    orbit_fail ORB-I06 "The compositor hasn't been built yet" \
        "There's no $PROFILE build to install. Run the installer without --no-build, or add --debug if you built a debug version." \
        "missing $COMP_BIN"
fi
if [ "$WALLPAPER" = true ] && [ ! -x "$WALLPAPER_BIN" ]; then
    orbit_fail ORB-I06 "The wallpaper service hasn't been built yet" \
        "There's no $PROFILE build of the wallpaper service to install. Run the installer without --no-build." \
        "missing $WALLPAPER_BIN"
fi
if wants layout && [ "$APPLET" = true ] && [ ! -x "$APPLET_BIN" ]; then
    orbit_fail ORB-I06 "The applet hasn't been built yet" \
        "There's no $PROFILE build of the Window Layout applet to install. Run the installer without --no-build, or use --no-applet." \
        "missing $APPLET_BIN"
fi

# --- Install for this user ---------------------------------------------------

orbit_step "Installing Orbit into $ORBIT_DATA"
if [ -e "$ORBIT_DATA" ] && ! orbit_owned_file "$ORBIT_DATA/owner"; then
    orbit_fail ORB-I08 "Another program is using Orbit's folder" \
        "$ORBIT_DATA already exists but wasn't created by this installer, so it was left alone. Move or remove it, then run the installer again." \
        "no $ORBIT_OWNER_LINE marker in $ORBIT_DATA/owner"
fi

install_prefix() {
    # Runs under `||`, where bash ignores set -e, so every step checks itself.
    local stage="$ORBIT_DATA/prefix.new" src="$APPLETS_DIR/cosmic-applet-tiling/data"
    rm -rf -- "$stage" || return 1
    # With --only, start from what's installed so the other parts stay. A
    # full install starts clean.
    if [ -n "$ONLY" ] && [ -d "$ORBIT_PREFIX" ]; then
        cp -a -- "$ORBIT_PREFIX" "$stage" || return 1
    fi
    install -d "$stage/bin" "$stage/share/orbit" "$stage/share/applications" \
        "$stage/share/icons/hicolor/scalable/apps" || return 1
    if [ "$WANT_SESSION" = true ]; then
        install -m 0755 "$COMP_BIN" "$stage/bin/cosmic-comp" || return 1
    fi
    install -m 0755 "$SESSION_DIR/orbit-report" "$stage/bin/orbit-report" || return 1
    install -m 0644 "$SESSION_DIR/lib.sh" "$stage/share/orbit/lib.sh" || return 1
    if [ "$WALLPAPER" = true ]; then
        install -m 0755 "$WALLPAPER_BIN" "$stage/bin/cosmic-bg" || return 1
        install -m 0755 "$WALLPAPER_CLI" "$stage/bin/orbit-wallpaper" || return 1
    fi
    if [ "$APPLET" = true ] && wants layout; then
        install -m 0755 "$APPLET_BIN" "$stage/bin/cosmic-applet-tiling" || return 1
        # Applets are panel plugins, not menu entries; drop the unregistered
        # COSMIC category so desktop-file validators stay quiet.
        grep -v '^Categories=COSMIC;$' "$src/com.system76.CosmicAppletTiling.desktop" \
            >"$stage/share/applications/com.system76.CosmicAppletTiling.desktop" || return 1
        install -m 0644 "$src"/icons/scalable/apps/com.system76.CosmicAppletTiling*.svg \
            "$stage/share/icons/hicolor/scalable/apps/" || return 1
    fi
    if [ "$APPLET" = true ]; then
        if wants corners && [ -x "$CORNERS_BIN" ]; then
            install -m 0755 "$CORNERS_BIN" "$stage/bin/orbit-applet-corners" || return 1
            grep -v '^Categories=COSMIC;$' "$CORNERS_SRC/data/com.studio72f.OrbitCorners.desktop" \
                >"$stage/share/applications/com.studio72f.OrbitCorners.desktop" || return 1
            install -m 0644 "$CORNERS_SRC"/data/icons/scalable/apps/com.studio72f.OrbitCorners*.svg \
                "$stage/share/icons/hicolor/scalable/apps/" || return 1
        fi
        if wants glass && [ -x "$GLASS_BIN" ]; then
            install -m 0755 "$GLASS_BIN" "$stage/bin/orbit-applet-glass" || return 1
            grep -v '^Categories=COSMIC;$' "$GLASS_SRC/data/com.studio72f.OrbitGlass.desktop" \
                >"$stage/share/applications/com.studio72f.OrbitGlass.desktop" || return 1
            install -m 0644 "$GLASS_SRC"/data/icons/scalable/apps/com.studio72f.OrbitGlass*.svg \
                "$stage/share/icons/hicolor/scalable/apps/" || return 1
        fi
        # A normal app, so it keeps its Settings category. The prefix's
        # share folder is only on XDG_DATA_DIRS inside Orbit sessions, so the
        # launcher entry only shows up there.
        if wants settings && [ -x "$SETTINGS_BIN" ]; then
            install -m 0755 "$SETTINGS_BIN" "$stage/bin/orbit-settings" || return 1
            install -m 0644 "$SETTINGS_SRC/data/com.studio72f.OrbitSettings.desktop" \
                "$stage/share/applications/com.studio72f.OrbitSettings.desktop" || return 1
            install -m 0644 "$SETTINGS_SRC"/data/icons/scalable/apps/com.studio72f.Orbit*.svg \
                "$stage/share/icons/hicolor/scalable/apps/" || return 1
        fi
    fi
    {
        echo "$ORBIT_DESCRIBE"
        echo "commit: $(git -C "$COMP_ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)"
        if [ "$APPLET" = true ]; then
            echo "applet: $(git -C "$APPLETS_DIR" rev-parse --short HEAD 2>/dev/null || echo unknown)"
        else
            echo "applet: system"
        fi
        echo "parts:$(printf ' %s' $PARTS)"
        echo "profile: $PROFILE"
        echo "installed: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    } >"$stage/share/orbit/build-info" || return 1
    # Swap in one step so a running Orbit session never sees a half-copied prefix.
    rm -rf -- "$ORBIT_DATA/prefix.old" || return 1
    if [ -d "$ORBIT_PREFIX" ]; then
        mv -- "$ORBIT_PREFIX" "$ORBIT_DATA/prefix.old" || return 1
    fi
    mv -- "$stage" "$ORBIT_PREFIX" || return 1
    rm -rf -- "$ORBIT_DATA/prefix.old"
}

# Standalone parts for a normal COSMIC session: programs in ~/.local/bin,
# launcher entries and icons in ~/.local/share. Every file is listed in
# $STANDALONE_LIST so the uninstaller removes exactly these.
STANDALONE_LIST="$ORBIT_DATA/standalone-files"
USER_BIN=$HOME/.local/bin
USER_SHARE=${XDG_DATA_HOME:-$HOME/.local/share}
install_standalone() {
    local list="$STANDALONE_LIST.new"
    : >"$list" || return 1
    [ -f "$STANDALONE_LIST" ] && cat -- "$STANDALONE_LIST" >>"$list"
    put() { # mode source destination
        install -D -m "$1" "$2" "$3" || return 1
        printf '%s\n' "$3" >>"$list"
    }
    if [ "$WALLPAPER" = true ]; then
        put 0755 "$WALLPAPER_BIN" "$USER_BIN/cosmic-bg" || return 1
        put 0755 "$WALLPAPER_CLI" "$USER_BIN/orbit-wallpaper" || return 1
    fi
    if [ "$APPLET" = true ] && wants corners && [ -x "$CORNERS_BIN" ]; then
        put 0755 "$CORNERS_BIN" "$USER_BIN/orbit-applet-corners" || return 1
        install -d "$USER_SHARE/applications" || return 1
        grep -v '^Categories=COSMIC;$' "$CORNERS_SRC/data/com.studio72f.OrbitCorners.desktop" \
            >"$USER_SHARE/applications/com.studio72f.OrbitCorners.desktop" || return 1
        printf '%s\n' "$USER_SHARE/applications/com.studio72f.OrbitCorners.desktop" >>"$list"
        local icon
        for icon in "$CORNERS_SRC"/data/icons/scalable/apps/com.studio72f.OrbitCorners*.svg; do
            put 0644 "$icon" "$USER_SHARE/icons/hicolor/scalable/apps/$(basename -- "$icon")" || return 1
        done
    fi
    sort -u -o "$STANDALONE_LIST" -- "$list" && rm -f -- "$list"
}

mkdir -p "$ORBIT_DATA"
printf '%s\n' "$ORBIT_OWNER_LINE" >"$ORBIT_DATA/owner"
if [ "$STANDALONE" = false ]; then
    install_prefix 2>&1 || orbit_fail ORB-I07 "Orbit couldn't be copied into your account" \
        "Copying the built files into $ORBIT_DATA failed. Check that the disk isn't full and that you own that folder, then try again." \
        "install_prefix failed"
    orbit_note "Installed $ORBIT_DESCRIBE ($PROFILE)."
else
    orbit_step "Installing for normal COSMIC sessions"
    install_standalone 2>&1 || orbit_fail ORB-I07 "Orbit's parts couldn't be copied into your account" \
        "Copying the built files into $USER_BIN and $USER_SHARE failed. Check that the disk isn't full and that you own those folders, then try again." \
        "install_standalone failed"
    if [ "$WALLPAPER" = true ]; then
        # COSMIC starts the wallpaper service by name, so ours only runs if
        # ~/.local/bin comes before /usr/bin in the session's PATH.
        session_path=${ORBIT_SESSION_PATH-}
        session_pid=
        [ -n "$session_path" ] || session_pid=$(pgrep -u "$(id -u)" -x cosmic-session | head -n 1 || true)
        if [ -n "$session_pid" ] && [ -r "/proc/$session_pid/environ" ]; then
            session_path=$(tr '\0' '\n' <"/proc/$session_pid/environ" | sed -n 's/^PATH=//p')
        fi
        first=$(IFS=:; for dir in ${session_path:-$PATH}; do
            if [ "$dir" = "$USER_BIN" ] || [ "$dir" = /usr/bin ]; then echo "$dir"; break; fi
        done)
        if [ "$first" != "$USER_BIN" ]; then
            orbit_warn ORB-W04 "COSMIC may not pick up the live wallpaper" \
                "COSMIC looks for its wallpaper service in /usr/bin before $USER_BIN, so it keeps using its own. Add $USER_BIN to the start of PATH in ~/.profile, then log out and in again."
        fi
    fi
    orbit_note "Installed:$(printf ' %s' $PARTS)"
fi

# Shaders go in the user's data folder, where orbit-wallpaper looks first.
if [ "$WALLPAPER" = true ]; then
    install -d "$USER_SHARE/orbit-wallpaper/shaders" \
        && install -m 0644 "$WALLPAPER_DIR"/data/shaders/*.glsl "$USER_SHARE/orbit-wallpaper/shaders/" \
        || orbit_fail ORB-I07 "The wallpaper shaders couldn't be copied" \
            "Copying the bundled shaders into $USER_SHARE/orbit-wallpaper failed. Check that the disk isn't full, then try again." \
            "install of shaders failed"
    # Restart the running wallpaper service so the new one takes over.
    if [ "${ORBIT_RESTART_WALLPAPER:-1}" = 1 ] && pgrep -u "$(id -u)" -x cosmic-bg >/dev/null 2>&1; then
        pkill -u "$(id -u)" -x cosmic-bg || true
        orbit_note "Restarted the wallpaper service. Pick one in Orbit Settings, or run: orbit-wallpaper list"
    fi
fi

if [ "$SYSTEM" = false ]; then
    orbit_note ""
    if [ "$WANT_SESSION" = true ]; then
        orbit_note "Built and installed for your account. Run ./install.sh without"
        orbit_note "--build-only to add Orbit to the login screen."
    else
        orbit_note "Done."
    fi
    exit 0
fi

# --- Login screen entry --------------------------------------------------------

orbit_step "Adding Orbit to the login screen"
launcher="$DESTDIR$SYSTEM_LAUNCHER"
desktop="$DESTDIR$SYSTEM_DESKTOP"
for target in "$launcher" "$desktop"; do
    if [ -e "$target" ] || [ -L "$target" ]; then
        orbit_owned_file "$target" || orbit_fail ORB-I08 "A file Orbit needs is already taken" \
            "$target exists but wasn't installed by Orbit, so it was left alone. Remove or rename it if you don't need it, then run the installer again." \
            "no $ORBIT_OWNER_LINE marker in $target"
    fi
done

if cmp -s -- "$SESSION_DIR/orbit-session" "$launcher" \
    && cmp -s -- "$SESSION_DIR/orbit.desktop" "$desktop"; then
    # Nothing changed for the login screen, so don't ask for the password.
    orbit_note ""
    orbit_note "Done. The login screen entry was already up to date."
    orbit_note "Save your work, log out, choose Orbit on the login screen, and log in."
    exit 0
fi

as_root=()
if [ -z "$DESTDIR" ]; then
    orbit_note "Your administrator password is needed to add two files:"
    orbit_note "  $SYSTEM_LAUNCHER and $SYSTEM_DESKTOP"
    as_root=(sudo --)
fi
{
    # Write next to the target and rename, so an interrupted install never
    # leaves a half-written launcher for the login screen to run.
    "${as_root[@]}" install -D -m 0755 "$SESSION_DIR/orbit-session" "$launcher.orbit-new" \
        && "${as_root[@]}" mv -f -- "$launcher.orbit-new" "$launcher" \
        && "${as_root[@]}" install -D -m 0644 "$SESSION_DIR/orbit.desktop" "$desktop.orbit-new" \
        && "${as_root[@]}" mv -f -- "$desktop.orbit-new" "$desktop"
} || orbit_fail ORB-I09 "Orbit couldn't be added to the login screen" \
    "Orbit is installed for your account, but the login screen entry wasn't added. This usually means the administrator password was cancelled or wrong. Run the installer again to retry." \
    "installing $launcher or $desktop failed"

orbit_note ""
if [ -n "$DESTDIR" ]; then
    orbit_note "Login screen files staged under $DESTDIR. The real login screen wasn't changed."
else
    orbit_note "Done. Save your work, log out, choose Orbit on the login screen, and log in."
    orbit_note "If it doesn't start, you'll get normal COSMIC and a notification explaining why."
fi
