Snippit v1
==========

This release supports:
- Full-screen capture in an X11 session
- Region selection with draggable and movable edge/corner handles
- Previewing and copying captures to the clipboard
- Saving captures as PNG
- Retaking a capture
- Hiding the Snippit window during capture
- Starting captures with keyboard shortcuts

Launch Snippit by opening Snippit.desktop, or run the snippit executable.
If Linux Mint asks, choose "Trust and Launch".

To create keyboard shortcuts, open System Settings > Keyboard > Shortcuts >
Custom Shortcuts and add commands using the executable's absolute path:

  "/path/to/snippit" --area
  "/path/to/snippit" --fullscreen

Assign an available key combination to each shortcut.

Requirements:
- Linux Mint or another Linux desktop running X11
- GTK4 runtime libraries

GTK4 is provided by the system and is not bundled with this release.
Wayland and multi-monitor capture are not supported in this version.
