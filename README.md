# Snippit

A lightweight desktop snipping tool for Linux Mint, built with Rust and GTK4.

## Screenshots

![Snippit home screen](screenshots/home.png)

![Region capture preview with save, copy, and retake actions](screenshots/region-preview.png)

Snippit currently supports full-screen capture and X11 region selection with draggable
corner and edge handles. Captures can be previewed, copied to the clipboard, or saved
as PNG. The preview also allows taking another screenshot.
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
