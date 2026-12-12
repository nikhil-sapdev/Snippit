# Snippit

A lightweight desktop snipping tool for Linux Mint, built with Rust and GTK4.

## Screenshots

![Snippit home screen](screenshots/home.png)

![Region capture preview with save, copy, and retake actions](screenshots/region-preview.png)

Snippit currently supports full-screen capture and X11 region selection with draggable
corner and edge handles. Captures can be previewed, copied to the clipboard, or saved
as PNG. The preview also allows taking another screenshot.
The Snippit window hides during capture and returns for the preview or when
region selection is canceled.
Region selection currently targets the primary X11 display.

## Requirements

- Rust and Cargo
- GTK4 development libraries
- An X11 session

On Linux Mint, GTK4 can be checked with:

```sh
pkg-config --modversion gtk4
```

## Run

```sh
cargo run
```

## Keyboard shortcuts

Snippit accepts `--area` and `--fullscreen` to start a capture directly. To
assign shortcuts in Linux Mint:

1. Build the release executable as described below.
2. Open **System Settings → Keyboard → Shortcuts → Custom Shortcuts** and add
   a shortcut for each action.
3. Use the absolute path to the executable as the command, followed by either
   `--area` or `--fullscreen`. For example:

   ```text
   /home/your-user/Documents/Snippit/target/release/snippit --area
   /home/your-user/Documents/Snippit/target/release/snippit --fullscreen
   ```

   Replace the path with your executable's location. Enclose the path in
   double quotes if it contains spaces.
4. Select each new shortcut and assign an available key combination.

Finish or cancel the current capture before starting another. These commands
work whether Snippit is already open or not.

## Build a small release binary

```sh
cargo build --release
```

The release profile optimizes for size, enables link-time optimization, and strips
the executable. GTK4 is dynamically linked from the system rather than bundled,
keeping the application package smaller and aligned with the host desktop.

## Release bundle

Build a size-optimized release executable with `cargo build --release`. GTK4 is
dynamically linked from the host system rather than bundled. The current release
targets X11 and captures from the primary display.
