# Orbit

Orbit is COSMIC with a scrolling layout. Windows open side by side on a strip that runs past the edge of the screen, and you scroll along it. Nothing gets squeezed.

It is a fork of [cosmic-comp](https://github.com/pop-os/cosmic-comp), COSMIC's compositor, plus a few panel applets, a settings app and a live wallpaper service. It is not a System76 project.

![Three windows on Orbit's strip, the left one running off the edge, with a live wallpaper showing through them](compositor/docs/images/strip.webp)

## Why it exists

Tiling is fine on a big monitor. On my 14-inch laptop it falls apart. Split the screen four ways and I get four seven-inch windows, and desktop apps aren't built for that, especially once scaling is turned up so text isn't tiny.

A scrolling layout fixes it. Every window keeps a usable width and stays open on a strip you can think of as a conveyor belt. You scroll to what you need.

PaperWM does this on GNOME, but it often takes a long time to catch up after a major GNOME release, and my habits are built around scrolling now. Karousel does it on KDE and feels less finished. Hyprland can do it, but it's a lot to set up if you're new to Linux. COSMIC already felt right, so I built it there.

## The trade-off

COSMIC applets can't change how windows are laid out, so Orbit replaces the compositor. That means you pick **Orbit** as a separate session on the login screen instead of switching it on inside COSMIC. I think that's worth it.

Everything else in COSMIC still works, including window stacks (Super+S), which gives you tabbed columns inside the strip.

## What's in it

- The scrolling layout: column widths, centering, focus that follows a touchpad swipe, an overview of the whole strip, a position bar, and per-app width rules. The full list is in [docs/roadmap.md](compositor/docs/roadmap.md).
- Corner radius controls for windows, the panel, the dock and the theme.
- Transparent windows, blur behind them, and a liquid glass effect.
- Live wallpapers: shaders and videos playing behind your windows, which look best through transparent ones. They pause on battery and behind fullscreen apps.
- **Orbit Settings**, one window for all of it.

It's built on Smithay and libcosmic, the same pieces COSMIC uses, so it looks and behaves like the rest of the desktop.

## Install

Arch is the main target. Orbit tracks COSMIC releases and is currently based on COSMIC epoch 1.12.0, so run the matching COSMIC version.

```bash
git clone https://github.com/72F-Studio/orbit-wm
cd orbit-wm
./install.sh
```

You need Rust and a few build libraries first. [What you need](compositor/docs/session.md#what-you-need) has the one command for Arch.

Then log out and choose **Orbit** on the login screen. `./uninstall.sh` takes it all out. [compositor/docs/session.md](compositor/docs/session.md) covers the options, logs and error codes.

### Just the wallpapers, or just the corners

You don't need the whole of Orbit. The live wallpapers and the Corners applet also work in normal COSMIC:

```bash
./install.sh --only wallpaper,corners
```

`./install.sh --list` shows every part.

## Layout of this repository

| Folder | What it is |
|---|---|
| `compositor/` | The cosmic-comp fork with the scrolling layout and visual effects |
| `applets/` | The cosmic-applets fork: Window Layout applet, Corners, Liquid Glass and Orbit Settings |
| `wallpaper/` | The cosmic-bg fork with live wallpapers |

All three keep their upstream history so they can follow each COSMIC release. `COSMIC_EPOCH` says which release Orbit is based on.

## How it was made

I'm a product designer. I don't hand-write code. Orbit was built with AI coding agents, with me directing the design, testing every build on my own machine and deciding what ships. It started from [cosmic_scrolling_prototype](https://github.com/miguel-das/cosmic_scrolling_prototype), an unmaintained AI-written prototype whose author invited forks.

I know a lot of Linux users don't want AI-written code anywhere near their desktop. That's fair, and you don't have to use it.

## For System76

I'd like to see this in COSMIC itself. If any of it is useful as a reference for a scrolling layout, take it. It's GPL-3.0, same as COSMIC. Until then I'll keep maintaining Orbit for people who want a little more from COSMIC.

## Licence

The compositor and applets are GPL-3.0-only, inherited from cosmic-comp and cosmic-applets. The wallpaper service is MPL-2.0, like cosmic-bg. See [NOTICE.md](NOTICE.md).

Problems go to [GitHub issues](https://github.com/72F-Studio/orbit-wm/issues).
