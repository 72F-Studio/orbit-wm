# Orbit roadmap

Candidate features, ranked by value. This list was drawn up in November 2026
from [PaperWM](https://github.com/paperwm/PaperWM) (GNOME) and
[Karousel](https://github.com/peterfajdiga/karousel) (KDE), with
[niri](https://github.com/YaLTeR/niri) as a tie-breaker. Effort: S small,
M medium, L large.

## Done

- Backdrop blur behind scrolling workspaces.
- New-window width presets (25/50/75/90%), custom width and per-app width
  rules (config file only so far).
- Focus follows scroll (opt-in, with a threshold).
- Maximize widens the column instead of floating the window.
- Centering policy (lazy, always, on overflow) and centring a lone column.
- New window position (next to focused, or at the end).
- Scroll the view by a column; focus first/last column.
- Move whole columns left/right and to the start/end.
- Equalize visible columns; expand to fill free space.
- Dim partly off-screen windows.
- Scratch layer toggle for floating windows.
- Strip position indicator.
- Focus crosses to the next monitor at the strip's edge.
- Strip overview; click a window to go to it.
- Focus and move columns by number (Super+Alt+1-9).
- Squeeze a neighbour on screen.
- Per-app widths from the focused window (Super+Alt+W), listed in the applet.
- Every Orbit action can be rebound in COSMIC Settings as an `orbit ...`
  custom shortcut.
- Collapsible Scrolling section in the applet.
- Per-workspace centering (Super+Alt+C), until logout.
- The overview ignores hover, so the pointer never points at the wrong window.
- Tabbed columns, through COSMIC's existing window stacks (Super+S).
- Orbit Settings: every setting in one window, with a first-run welcome,
  blur and glass, corners, window rules and a styleable position bar.
- Empty desktop switch in Orbit Settings (COSMIC Files' own setting).
- Swipe glide: a released three-finger swipe carries on with its speed and
  snaps to a column edge, or a column centre when centering is Always.
- Hot corner for the strip overview, off by default.
- Focus flash: the outline pulses after a jump by number, from the
  overview, or to the first or last column.
- Position bar shape, track, thickness, length and gap.
- Per-app blur behind windows, with an All windows rule.
- Rubber-band at the strip ends, on by default.
- Game mode: on a screen with a fullscreen window, glass falls back to
  frost and the hot corner (optionally three-finger swipes) stop.
- Battery saving: glass to frost, and optionally no backdrop blur and
  quicker animations, while unplugged.
- Animation speed for the strip, and an open animation (appear, fade,
  fade and grow).
- Close animation (disappear, fade, fade and shrink) for tiled and floating
  windows, from a picture taken just before the window's contents go.
- Drag a window onto another in the strip overview to move its column.
- Frame timing overlay, without a debug build.
- Orbit Settings: Motion and performance page, starting points, Undo,
  search, panel and menu opacity, export and import, a moving picture of
  the strip on the welcome page.
- Live wallpapers: shaders and videos, with a page in Orbit Settings.
- `orbit-settings list|get|set|reset|export|import` from a terminal.

## Next

Ranked from a survey of the most-used GNOME extensions, KWin scripts,
Hyprland plugins and niri features (store downloads and GitHub stars,
22 November 2026). Each one gets its settings in Orbit Settings. C is the
compositor, A a panel applet, App is Orbit Settings alone.

| Feature | From | Notes | Effort | Where |
|---|---|---|---|---|
| Four-finger swipe opens the overview | niri, GNOME | Pairs with swipe glide | S | C |
| Rounded corners on app windows, with shadow | Rounded Window Corners Reborn, KDE-Rounded-Corners | Clip every client to the Windows radius from Corners | S–M | C |
| Focus ring gradient | niri | An Oklch gradient along the active outline | S | C |
| Drag to reorder outside the overview, with an insert hint | niri, PaperWM, Karousel | Super+drag, a line shows where it lands, edges auto-scroll. Dropping onto a window in the overview is done | M | C |
| Close animation for a tab in a stack, and for fullscreen windows | | Both still go at once | S | C |
| Frame overlay numbers | | Average and worst frame time as text next to the bars | S | C |
| Respect a system reduced-motion setting | GNOME | When COSMIC gains one, animation speed and the welcome picture follow it | S | C, App |
| Most-recent window switcher with thumbnails | Coverflow Alt-Tab, AATWS | Picking a window scrolls the strip to it. Check COSMIC's Alt-Tab first | M | C |
| Window rules beyond width | Auto Move Windows, PiP on top | Open on a workspace or output, start floating, keep on top | M | C |
| Hide chosen apps from screen sharing | niri | Password managers show as a blank box | S–M | C |
| Workspace bar with names and app icons | Space Bar | Pairs with the position bar | S | A |
| Show the workspace's centering mode | | An on-screen hint when Super+Alt+C changes it | S | C |
| Keep per-workspace centering across logins | | Needs stable workspace identities | M | C |

Later: carry windows across workspaces (PaperWM), reflow animation for
width changes, scratch layer animation, jump hints over columns, drag
between workspaces in the overview, snap zones for floating windows, dim
unfocused windows, shake to find the cursor, a tab bar for tabbed columns.

Not for Orbit: clipboard managers, system monitors, dock or menu
replacements (COSMIC has its own), dynamic tiling layouts (they fight the
strip), radial launchers.

## Maintenance

- Merge each COSMIC epoch tag into all three folders, then update `COSMIC_EPOCH`
  at the root:

  ```bash
  git fetch --no-tags https://github.com/pop-os/cosmic-comp.git refs/tags/epoch-X.Y.Z
  git merge -Xsubtree=compositor FETCH_HEAD
  git fetch --no-tags https://github.com/pop-os/cosmic-applets.git refs/tags/epoch-X.Y.Z
  git merge -Xsubtree=applets FETCH_HEAD
  git fetch --no-tags https://github.com/pop-os/cosmic-bg.git refs/tags/epoch-X.Y.Z
  git merge -Xsubtree=wallpaper FETCH_HEAD
  ```

  Keep Orbit code in its own files
  (`src/shell/layout/scrolling/`, `src/backend/render/scrolling_backdrop.rs`)
  and keep hooks in upstream files small and marked `// Orbit:`.
