CONTROLS

  Click         look around with the mouse
  Escape        release the mouse
  W A S D       move
  Q / E         down / up
  Shift         move faster
  M             mute
  F3            show or hide the performance window

You fly freely and can go through walls.


STARTING THE GAME

Windows (64-bit)
  Extract the whole ZIP first, then open demo.exe. If Windows shows
  "Windows protected your PC", choose More info, then Run anyway.

macOS 26 or later (Apple silicon)
  Open demo.app. macOS blocks it the first time, because it is not signed by
  a registered developer. Open System Settings > Privacy & Security, scroll
  down, and choose Open Anyway.

Linux (64-bit)
  Extract the archive and run ./demo.


OPTIONAL LIGHTMAPPED MAP

The default map is reactor_painted_lit. To select the lightmapped version:

Windows
  demo.exe --map reactor_painted_lightmapped

macOS
  demo.app/Contents/MacOS/demo --map reactor_painted_lightmapped

Linux
  ./demo --map reactor_painted_lightmapped


IF IT DOES NOT START

Windows and Linux need a graphics driver that supports Vulkan 1.4, so update
your graphics driver first. Older graphics cards may never support it.
