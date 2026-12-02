# Notice

This is a modified version of [cosmic-bg](https://github.com/pop-os/cosmic-bg)
by System76, kept as Orbit's wallpaper service. It is not a System76 project
and is not supported by the COSMIC developers.

## Licence

MPL-2.0, the same as upstream. Orbit's additions use the same licence, so
they can go back into cosmic-bg. The upstream copyright notices are kept
unchanged.

## Modifications

Orbit's code lives in `src/live/` and `src/cli.rs`, with small hooks in
`src/main.rs` marked `// Orbit:`. It adds a GPU subsurface above each
display's static wallpaper that plays a shader or a video, the `orbit-wallpaper`
command, and the bundled shaders in `data/shaders/`, which Orbit wrote.

| Date       | Change                                                       |
|------------|--------------------------------------------------------------|
| 2026-12-02 | Imported upstream `epoch-1.12.0`; live shader and video wallpapers added. |
