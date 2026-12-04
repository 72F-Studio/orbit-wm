# Trying Orbit

Orbit installs as an extra entry on the login screen. The normal **COSMIC**
session stays installed and unchanged, so you can switch back at any time.

## What you need

- COSMIC installed from your distribution. Orbit replaces only the
  compositor; the panel, settings and apps are your normal COSMIC ones.
- Orbit and your COSMIC should be the same version. The installer warns you
  (`ORB-W01`) when they differ.
- Rust and the build libraries. On Arch-based systems:

  ```bash
  sudo pacman -S --needed rust base-devel libinput libxkbcommon mesa libdisplay-info seatd pixman dav1d
  ```

- The `applets/` folder of the same checkout, for the Window Layout applet
  with its Scrolling button. Without it the panel keeps COSMIC's own applet,
  and the keyboard shortcuts still work.

## Install

Clone the repository:

```bash
git clone https://github.com/72F-Studio/orbit-wm.git
cd orbit-wm
```

Then run the installer:

```bash
compositor/session/install.sh
```

This builds all three projects (the first release build takes a while), copies
them into `~/.local/share/orbit/prefix`, and asks for your administrator
password to add two files:

- `/usr/local/bin/orbit-session`, the session launcher.
- `/usr/share/wayland-sessions/orbit.desktop`, the login screen entry.

Then save your work, log out, choose **Orbit** on the login screen, and log in.

After you change the code, run `compositor/session/install.sh` again and log in again.
The installed copy doesn't change while you rebuild, so a running Orbit
session never picks up a half-built binary.

Useful options: `--build-only` (no login screen entry and no password),
`--debug` (faster to build), `--no-build` (install what's already built), and
`--no-applet`. Run `compositor/session/install.sh --help` for the full list.

### Installing only some parts

`--only` installs the parts you name and leaves the rest as they are.
`./install.sh --list` shows them:

| Part | What it is | Needs Orbit |
|---|---|---|
| `session` | The Orbit compositor and its login screen entry | |
| `layout` | Window Layout panel applet with the Scrolling button | Yes |
| `glass` | Liquid Glass panel applet | Yes |
| `settings` | Orbit Settings | Yes |
| `corners` | Corners panel applet for the dock, panel and theme | No |
| `wallpaper` | Live wallpapers | No |

Without the `session` part, and with no Orbit installed, the standalone
parts go into `~/.local/bin` and `~/.local/share` for normal COSMIC
sessions:

```bash
./install.sh --only wallpaper,corners
```

COSMIC starts its wallpaper service by name, so the live wallpaper service
only takes over when `~/.local/bin` comes before `/usr/bin` in the session's
PATH. The installer checks and warns (`ORB-W04`) when it doesn't.
`./uninstall.sh --only wallpaper` removes one part again.

### Live wallpapers

The wallpaper part replaces COSMIC's wallpaper service with a copy that can
play a shader or a video on top of your wallpaper. The static wallpaper is
still set in COSMIC Settings and shows underneath, while a live one starts and
when it's off.

In Orbit, pick one on the **Live wallpaper** page of Orbit Settings. In normal
COSMIC, or from a terminal, use `orbit-wallpaper`:

```bash
orbit-wallpaper list            # the bundled shaders
orbit-wallpaper shader drift    # play one, by name or by file path
orbit-wallpaper video clip.mp4  # loop a video, without sound
orbit-wallpaper off             # static wallpaper only
orbit-wallpaper status          # current settings and the last problem
```

Most shaders from Shadertoy paste in unchanged: save the code as a `.glsl`
file and pass its path. Shaders that read textures (`iChannel0` to `3`)
see black for now.

Videos play through mpv, so install it first (on Arch-based systems:
`sudo pacman -S mpv`). Anything mpv can open works. A video fills the display,
cropping what doesn't fit, and uses the graphics card to decode when mpv can.

| Setting | Command | Default |
|---|---|---|
| Frames per second, shaders only | `orbit-wallpaper fps 30` | 30 |
| Share of the display's pixels drawn, shaders only | `orbit-wallpaper scale 0.5` | 0.5 |
| Pause on battery | `orbit-wallpaper battery on` | On |
| Pause behind a fullscreen window | `orbit-wallpaper fullscreen on` | On |

It also stops drawing on a display the compositor isn't showing.

## Using it

On your first Orbit login, tiled workspaces scroll. Turn tiling on for a
workspace with **Super+Y** or the Window Layout applet. Then:

| Keys | Action |
|---|---|
| Super+Left / Super+Right | Focus the column to the left or right. At the edge, focus moves to the next monitor |
| Super+Shift+Left / Right | Move the window left or right |
| Super+Shift+Up / Down | Put the window above or below another one in the same column, or move it up or down there. Super+Shift+Left / Right takes it back out |
| Super+Ctrl+Up / Super+Ctrl+Down | Switch workspace (stacked vertically while scrolling) |
| Super+C | Centre the focused column |
| Super+R / Super+Shift+R | Cycle the column width up or down |
| Super+M | Toggle the column between full width and its previous width |
| Super+S | Turn the window into a tabbed stack; new windows join it |
| Super+PageUp / PageDown | Scroll the view one column, focus stays |
| Super+Home / End | Focus the first or last column |
| Super+Shift+PageUp / PageDown | Move the whole column left or right |
| Super+Shift+Home / End | Move the whole column to the start or end |
| Super+E | Give the columns on screen equal widths |
| Super+Shift+E | Widen the focused column into free space |
| Super+[ / Super+] | Squeeze the left or right neighbour on screen next to the focused column |
| Super+Alt+1–9 | Focus column 1–9 |
| Super+Alt+Shift+1–9 | Move the focused column to position 1–9 |
| Super+Alt+W | Open the focused window's app at its current width from now on |
| Super+Alt+C | Cycle this workspace's scrolling: as needed, centre, centre if hidden, then back to your global setting. Lasts until you log out |
| Super+G | Float the window above the strip, or put it back in. Floating windows stay put while the strip scrolls |
| Super+Shift+G | Make the window sticky: it floats and stays on screen when you switch workspace. Press again to put it back on the workspace you're on |
| Super+` | Hide or show the workspace's floating windows (scratch layer) |
| Super+Shift+O | Overview: zoom out to see the whole strip. Click a window to go to it; Escape closes it. Windows don't react to hover while it's open |
| Three-finger swipe sideways | Pan the strip |

Orbit's own shortcuts only apply on tiled scrolling workspaces, and never
override a shortcut you set in COSMIC Settings. Super+Shift+G also works on
untiled workspaces while the engine is Scrolling.

### Changing Orbit's shortcuts

In **COSMIC Settings → Keyboard → Keyboard shortcuts → Custom shortcuts**, add
a shortcut whose command is `orbit` followed by an action. Orbit runs it
itself; in the normal COSMIC session nothing happens. To turn off one of
Orbit's default keys, give that key a different shortcut there.

| Command | Action |
|---|---|
| `orbit center` | Centre the focused column |
| `orbit scroll-left`, `orbit scroll-right` | Scroll the view one column |
| `orbit focus-first`, `orbit focus-last` | Focus the first or last column |
| `orbit focus-column N` | Focus column N (from 1) |
| `orbit move-column-left`, `orbit move-column-right` | Move the whole column |
| `orbit move-column-first`, `orbit move-column-last` | Move the column to the start or end |
| `orbit move-to-column N` | Move the column to position N |
| `orbit equalize`, `orbit expand` | Equal widths on screen; widen into free space |
| `orbit squeeze-left`, `orbit squeeze-right` | Fit a neighbour on screen |
| `orbit remember-width` | Keep the focused app's current width |
| `orbit scratch` | Hide or show floating windows |
| `orbit sticky` | Keep the window on screen across workspaces, or stop |
| `orbit overview` | Toggle the overview |
| `orbit centering` | Cycle this workspace's centering |

The applet switches between **Floating**, **Tiling** (COSMIC's classic layout)
and **Scrolling**, for the current workspace and for new workspaces. The
engine choice is global and stored in
`~/.config/cosmic/com.system76.CosmicComp/v1/tiling_engine`; normal COSMIC
ignores it.

While the engine is Scrolling, the applet also has a **Scrolling settings**
section (click it to open):

| Setting | What it does | Default |
|---|---|---|
| New window width | Column width for newly opened windows: 25%, 50%, 75%, 90% or a custom 25–100% | 50% |
| Focus the window you scroll to | A touchpad pan focuses the window it scrolls into, once enough of it is on screen | Off |
| Once this much of it is on screen | How much of that window must be visible first | 60% |
| When you lift your fingers | After a pan has moved focus: leave the view where it is, scroll just enough to show the whole window, or centre it | Stay where it is |
| Blur the desktop behind windows | Blurs the wallpaper and desktop icons behind a scrolling workspace | On |
| When focus moves | Scroll as needed, always centre the focused column, or centre it only if it was hidden | Scroll as needed |
| New windows open | Next to the focused window, or at the end of the strip | Next to focused |
| Centre a lone window | A workspace with one narrower window shows it mid-screen | Off |
| Dim windows partly off screen | Draws them at 60% opacity | Off |
| Show position bar | Thin bar at the bottom marking the visible part of the strip | On |

**Orbit Settings** (in the app grid) has every Orbit setting, including the
ones above, glass, corners, window rules, and a **Motion and performance**
page:

| Setting | What it does | Default |
|---|---|---|
| Starting points | Calm, Fast or Laptop set a few settings together. Everything stays changeable on its own | None picked |
| Animation speed | 0.5× to 2× for the strip and windows | 1.0× |
| New windows | Appear at once, fade in, or fade and grow | Fade and grow |
| Closing windows | Disappear at once, fade out, or fade and shrink | Fade and shrink |
| Stretch at the ends | Swiping past the first or last window pulls the strip a little, then it springs back | On |
| Game mode | On a screen showing a fullscreen window: plain blur instead of glass, no hot corner, optionally no three-finger swipes | On (swipes stay on) |
| Save power on battery | While unplugged: plain blur instead of glass, optionally no blurred desktop and quicker animations | On (glass only) |
| Show frame timing | Bars in the top left, one per frame, green on time, amber late, red dropped | Off |

Undo in the header steps back through your changes, and search finds any
setting by name.

**From a terminal**, `orbit-settings` takes commands. Reading works anywhere;
changing needs an Orbit session.

```sh
orbit-settings list effects                 # every setting under effects
orbit-settings get scrolling.swipe_glide
orbit-settings set effects.animation_speed 1.5
orbit-settings set effects.window_animation Fade
orbit-settings set corners.dock 14          # 0 to 32, pill, or auto to follow Roundness
orbit-settings set panel_opacity 0.7        # or auto for the theme's own
orbit-settings set desktop.icons false      # also desktop.trash, desktop.drives
orbit-settings set bluetooth.audio_sink true
orbit-settings set wallpaper.source drift   # a shader's name, a file, or none
orbit-settings preset calm                  # or fast, laptop
orbit-settings add-rule width org.gnome.Nautilus 0.5
orbit-settings remove-rule width org.gnome.Nautilus
orbit-settings reset effects                # or all
orbit-settings export ~/orbit.ron
orbit-settings import ~/orbit.ron           # keys the file leaves out are kept
```

**Per-app widths:** press Super+Alt+W on a window to open that app at its
current width from now on. The applet lists the saved widths under
**Per-app widths**, with a Remove button for each. You can also edit
`~/.config/cosmic/com.system76.CosmicComp/v1/scrolling` directly, for example:

```ron
(
    new_column_width: 0.5,
    width_rules: [
        (app_id: "org.kde.kate", width: 0.9),
        (app_id: "brave-browser", width: 0.75),
    ],
)
```

Fields you leave out keep their defaults. App IDs match exactly, ignoring
case. An app's ID is usually its `.desktop` file name without the extension
(for example `org.kde.kate` for `/usr/share/applications/org.kde.kate.desktop`).

They're stored together in the `scrolling` key next to `tiling_engine`.

**Maximize** on a scrolling workspace widens the window's column to the full
screen, and maximizing again restores its width. Apps that reopen maximized,
such as browsers, open at the new-window width instead.

Orbit uses your normal COSMIC settings (wallpaper, panel, keyboard and so on),
so changes you make in one session appear in the other.

## When something goes wrong

- **Orbit doesn't start:** the launcher starts normal COSMIC instead and
  shows a notification with an error code. A broken install never leaves you
  without a desktop.
- **The login screen loops or the screen stays black:** choose **COSMIC** on
  the login screen. If you can't, press Ctrl+Alt+F3, log in, and run
  `compositor/session/uninstall.sh`.
- **To report a problem**, run:

  ```bash
  ~/.local/share/orbit/prefix/bin/orbit-report
  ```

  It saves a report with your user name, home folder, host name, email
  addresses and window titles removed, lets you read it, and offers to open a
  new GitHub issue for you to attach it to. Nothing is uploaded unless you
  attach it yourself.

Logs are in `~/.local/state/orbit/`: `install.log`, `uninstall.log` and
`session.log`.

### Error codes

| Code    | Meaning                                                       |
|---------|---------------------------------------------------------------|
| ORB-I01 | Rust (`cargo`) isn't installed                                |
| ORB-I02 | COSMIC isn't installed (`/usr/bin/start-cosmic` missing)      |
| ORB-I04 | The compositor failed to build                                |
| ORB-I05 | The Window Layout applet failed to build                      |
| ORB-I06 | `--no-build` was used, but there's no build to install        |
| ORB-I07 | Copying into `~/.local/share/orbit` failed                    |
| ORB-I08 | A file or folder Orbit needs belongs to something else         |
| ORB-I09 | Adding the login screen files failed (often a cancelled password) |
| ORB-I10 | The installer was run as root                                 |
| ORB-I11 | `--destdir` isn't an absolute path                            |
| ORB-I12 | No longer used (the applets' `Cargo.lock` backup, before the two repos were merged) |
| ORB-I13 | The wallpaper service failed to build                         |
| ORB-I14 | `--only` named a part that doesn't exist                      |
| ORB-W01 | Orbit and the installed COSMIC are different versions          |
| ORB-W02 | The `applets/` folder wasn't found; COSMIC's applet is used |
| ORB-W03 | Orbit-only parts were installed without Orbit's compositor     |
| ORB-W04 | COSMIC finds `/usr/bin` before `~/.local/bin`, so it keeps its own wallpaper service |
| ORB-S01 | Orbit's compositor isn't installed; normal COSMIC was started  |
| ORB-S02 | COSMIC's session launcher is missing                          |
| ORB-S03 | `orbit-session` was run inside a running desktop               |
| ORB-U01 | The uninstaller found a file Orbit didn't create, and left it  |
| ORB-U02 | Removing Orbit's files failed                                 |
| ORB-U03 | The uninstaller was run as root                               |
| ORB-U04 | The uninstaller was run inside an Orbit session               |
| ORB-U05 | `--only` named a part that doesn't exist                      |
| ORB-L01 | Live wallpaper: `libEGL.so.1` couldn't be loaded              |
| ORB-L02 | Live wallpaper: EGL couldn't give an OpenGL ES 3 context      |
| ORB-L03 | Live wallpaper: the shader file couldn't be read              |
| ORB-L04 | Live wallpaper: the shader didn't compile; the detail has the compiler's message |
| ORB-L05 | Live wallpaper: the display's drawing surface couldn't be made |
| ORB-L06 | Live wallpaper: mpv's library (`libmpv.so.2`) couldn't be loaded; install mpv |
| ORB-L07 | Live wallpaper: the video player couldn't start              |
| ORB-L08 | Live wallpaper: mpv can't play the file; the detail says why  |
| ORB-L10 | `orbit-wallpaper`: its settings couldn't be opened            |
| ORB-L11 | `orbit-wallpaper`: no shader file or bundled shader by that name |
| ORB-L12 | `orbit-wallpaper`: a setting wasn't saved                     |
| ORB-L13 | `orbit-wallpaper`: there's no video file at that path         |
| ORB-L14 | `orbit-wallpaper`: a number or on/off value is missing or out of range |
| ORB-C01 | Corners applet: a bar's settings store couldn't be opened |
| ORB-C02 | Corners applet: a bar's corner radius couldn't be read     |
| ORB-C03 | Corners applet: writing a bar's corner radius failed       |
| ORB-C04 | Corners applet: saving its own pinned values failed        |
| ORB-C05 | Corners applet: a theme settings store couldn't be opened  |
| ORB-C06 | Corners applet: reading or writing theme corners failed    |
| ORB-P01 | Orbit Settings: this desktop isn't COSMIC                  |
| ORB-P02 | Orbit Settings: a normal COSMIC session, not Orbit         |
| ORB-P03 | Orbit Settings: Orbit's compositor isn't the one running   |
| ORB-P10 | Orbit Settings: the compositor's settings couldn't be opened |
| ORB-P11 | Orbit Settings: saving a scrolling, engine or motion setting failed |
| ORB-P12 | Orbit Settings: saving a glass setting failed              |
| ORB-P13 | Orbit Settings: reading or writing theme corners failed    |
| ORB-P14 | Orbit Settings: writing a panel or dock radius failed      |
| ORB-P15 | Orbit Settings: saving the Corners applet's pins failed    |
| ORB-P16 | Orbit Settings: saving window rules failed                 |
| ORB-P17 | Orbit Settings: saving its own preferences failed          |
| ORB-P18 | Orbit Settings: COSMIC Files' desktop setting failed       |
| ORB-P19 | Orbit Settings: the Bluetooth audio setting failed         |
| ORB-P20 | Orbit Settings: no setting by that name (command line)     |
| ORB-P21 | Orbit Settings: the value doesn't fit the setting          |
| ORB-P22 | Orbit Settings: an import file couldn't be read or isn't Orbit's |
| ORB-P23 | Orbit Settings: writing an export file failed              |
| ORB-P24 | Orbit Settings: panel and menu opacity couldn't be changed |
| ORB-P25 | Orbit Settings: the live wallpaper's settings couldn't be opened |
| ORB-P26 | Orbit Settings: saving a live wallpaper setting failed      |
| ORB-P27 | Orbit Settings: the file picker didn't open                 |
| ORB-P28 | Orbit Settings: the wallpaper part isn't installed          |

Codes are stable: a code always keeps its meaning, and a removed code is
never reused.

## Uninstall

Log in to normal COSMIC, then run:

```bash
compositor/session/uninstall.sh
```

It removes only files Orbit's installer created. Add `--purge` to also delete
the logs and reports in `~/.local/state/orbit`.

## Testing the scripts

```bash
python3 -m unittest discover -s session/tests -v
```

The tests use a throwaway home folder and a staging directory. They never
touch the real login screen, systemd user manager or COSMIC settings.
