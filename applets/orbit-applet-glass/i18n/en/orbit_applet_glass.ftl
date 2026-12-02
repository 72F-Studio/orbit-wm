liquid-glass = Liquid glass
liquid-glass-note = Blurred panels, menus and apps bend the background at their edges and catch light along the rim. Changes show as you drag.

section-shape = Shape
section-light = Light
section-material = Material
section-windows = Windows

windows-note = Glass behind windows that don't ask for blur. The window turns see-through at the opacity you set, so text gets fainter too. Works with glass off as plain frosted blur.
all-windows = All windows
all-windows-note = Every window without a rule of its own.
title-bars = Include title bars
title-bars-note = One pane of glass over the window and the title bar COSMIC draws for it. Off, only the window's content gets glass.
only-with-glass = Only while liquid glass is on
only-with-glass-note = Off, these windows get plain frosted blur when glass is turned off.
add-open-app = Add an open app
open-apps-unavailable = The list of open apps couldn't be read. Type an app's ID instead.
add-by-id = Or type an app's ID
app-id-placeholder = org.example.App
add = Add
remove = Remove

bezel = Edge width
bezel-note = How far in from the edge the glass curves.
refraction = Bend
refraction-note = How far the background shifts at the very edge.
falloff = Bend falloff
falloff-note = Low spreads the bend wide and soft. High keeps it tight to the edge.
chromatic = Colour split
chromatic-note = Red and blue fringes where the glass bends most.

rim = Stroke
rim-note = Brightness of the lit edge.
stroke-width = Stroke width
stroke-width-note = How thick the lit edge is.
light-angle = Light angle
light-angle-note = Where the light comes from. 0° is straight above.
sheen = Sheen
sheen-note = Soft glow just inside the lit edge.
glint = Opposite glint
glint-note = Light on the edge facing away from it.

opacity = Background opacity
opacity-note = How solid panels and menus look behind their content. Saved to the theme when you let go.
opacity-theme = Follows the theme ({ $value }). Switch on to set your own.
blur = Blur
blur-note = How much the background is blurred. Clear is none.
saturation = Vibrancy
saturation-note = Colour boost for what shows through.
brightness = Brightness
brightness-note = Lighter or darker glass.
contrast = Contrast
contrast-note = Contrast of what shows through.
grain = Grain
grain-note = Fine noise that hides banding in soft gradients.

reset = Reset look to defaults
view-more = View more
view-less = View less
error-code = Error code: { $code }
report = Report on GitHub
report-note = Opens a new issue with the code and details above. Nothing is sent until you submit it.
dismiss = Dismiss

g01-headline = Glass settings unavailable
g01-description = Orbit's settings couldn't be opened, so the glass can't be changed from here. Log out and back in, then try again.
g01-why = The settings store for the compositor (com.system76.CosmicComp) couldn't be opened.

g02-headline = Couldn't read your glass settings
g02-description = The sliders show the defaults, which may not match what's on screen. Moving any of them saves a fresh copy.
g02-why = The liquid_glass setting exists but couldn't be read. It may have been edited by hand and left with a typo.

g03-headline = Glass didn't change
g03-description = The new setting wasn't saved. Try again. If it keeps happening, report it.
g03-why = Writing the liquid_glass setting failed.

g04-headline = Opacity couldn't be changed
g04-description = Your theme's settings couldn't be read in full, so they were left alone rather than risk resetting your colours. Open Settings › Appearance once, change nothing, close it, then try again.
g04-why = A theme Builder (Dark or Light) is missing a key or couldn't be read.

g05-headline = Opacity didn't change
g05-description = The new opacity wasn't saved to the theme. Try again. If it keeps happening, report it.
g05-why = Writing alpha_map or rebuilding the theme failed.

g06-headline = Your choices weren't remembered
g06-description = The glass changed, but the applet's own settings weren't saved, so opacity may go back after you log in. Try again.
g06-why = Saving the applet's own settings (com.studio72f.OrbitGlass) failed.
