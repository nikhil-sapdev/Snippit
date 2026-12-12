mod capture;
mod selector;

use std::{cell::RefCell, ffi::CString, rc::Rc, time::Duration};

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Label, Orientation,
    gdk, gio, glib,
};

const APP_ID: &str = "io.github.snippit.Screenshot";
// Allow the X11 compositor time to remove the hidden windows before capture.
const CAPTURE_HIDE_DELAY: Duration = Duration::from_millis(200);

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    for (name, description) in [
        ("area", "Capture a selected area"),
        ("fullscreen", "Capture the full screen"),
    ] {
        app.add_main_option(
            name,
            glib::Char(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            description,
            None,
        );
    }

    let home = Rc::new(RefCell::new(None));
    let activate_home = home.clone();
    app.connect_activate(move |app| {
        let already_created = activate_home.borrow().is_some();
        let home = ensure_home(app, &activate_home);
        if let Some(window) = app.active_window().filter(|window| window.is_visible()) {
            window.present();
        } else if !already_created || home.window.is_visible() {
            home.window.present();
        }
    });
    app.connect_command_line(move |app, command| {
        let options = command.options_dict();
        let mode = match capture_mode(
            options.contains("area"),
            options.contains("fullscreen"),
            command.arguments().len() > 1,
        ) {
            Ok(mode) => mode,
            Err(error) => {
                command_error(command, error);
                return glib::ExitCode::FAILURE;
            }
        };
        let Some(mode) = mode else {
            app.activate();
            return glib::ExitCode::SUCCESS;
        };

        if let Some(existing) = home.borrow().as_ref() {
            if !existing.window.is_visible() || app.windows().len() > 1 {
                command_error(
                    command,
                    "Finish the current capture before starting another.",
                );
                return glib::ExitCode::FAILURE;
            }
        }
        let home = ensure_home(app, &home);
        match mode {
            CaptureMode::Area => open_area_selector(app, &home.window, &home.status),
            CaptureMode::Fullscreen => capture_full_screen(app, &home.window, &home.status),
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}

fn command_error(command: &gio::ApplicationCommandLine, message: &str) {
    let message = CString::new(message).expect("command error contains a null byte");
    // The literal format and CString stay valid for the duration of this call.
    unsafe {
        gio::ffi::g_application_command_line_printerr(
            command.to_glib_none().0,
            c"%s\n".as_ptr(),
            message.as_ptr(),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureMode {
    Area,
    Fullscreen,
}

fn capture_mode(
    area: bool,
    fullscreen: bool,
    has_arguments: bool,
) -> Result<Option<CaptureMode>, &'static str> {
    if has_arguments {
        return Err("Unexpected argument. Use --help for usage.");
    }
    match (area, fullscreen) {
        (false, false) => Ok(None),
        (true, false) => Ok(Some(CaptureMode::Area)),
        (false, true) => Ok(Some(CaptureMode::Fullscreen)),
        (true, true) => Err("Choose either --area or --fullscreen, not both."),
    }
}

#[derive(Clone)]
struct Home {
    window: ApplicationWindow,
    status: Label,
}

fn ensure_home(app: &Application, home: &RefCell<Option<Home>>) -> Home {
    let mut home = home.borrow_mut();
    home.get_or_insert_with(|| build_window(app)).clone()
}

fn build_window(app: &Application) -> Home {
    load_styles();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Snippit")
        .default_width(860)
        .default_height(600)
        .build();

    let page = GtkBox::new(Orientation::Vertical, 0);
    page.add_css_class("page");

    let header = GtkBox::new(Orientation::Horizontal, 0);
    header.add_css_class("header");

    let brand = Label::new(Some("snippit"));
    brand.add_css_class("brand");
    header.append(&brand);

    let platform = Label::new(Some("LINUX MINT"));
    platform.add_css_class("platform-badge");
    platform.set_halign(Align::End);
    platform.set_hexpand(true);
    header.append(&platform);
    page.append(&header);

    let content = GtkBox::new(Orientation::Vertical, 22);
    content.add_css_class("content");
    content.set_valign(Align::Center);
    content.set_halign(Align::Center);
    content.set_vexpand(true);

    let eyebrow = Label::new(Some("A LITTLE TOOL FOR THE MOMENT"));
    eyebrow.add_css_class("eyebrow");
    content.append(&eyebrow);

    let title = Label::new(Some("Capture what matters."));
    title.add_css_class("title");
    content.append(&title);

    let description = Label::new(Some(
        "Pick a region or capture your whole screen. Keep it simple, quick, and right at home on your desktop.",
    ));
    description.add_css_class("description");
    description.set_wrap(true);
    description.set_max_width_chars(64);
    description.set_justify(gtk::Justification::Center);
    content.append(&description);

    let status = Label::new(Some("Single display · X11 capture"));
    status.add_css_class("status");

    let modes = GtkBox::new(Orientation::Horizontal, 14);
    modes.add_css_class("modes");
    modes.set_halign(Align::Center);
    let area_mode = mode_button("⌖", "Select an area", "Drag to choose a region");
    let full_mode = mode_button("▣", "Full screen", "Capture the whole display");

    let area_app = app.clone();
    let area_parent = window.clone();
    let area_status = status.clone();
    area_mode.connect_clicked(move |_| {
        open_area_selector(&area_app, &area_parent, &area_status);
    });

    let full_app = app.clone();
    let full_parent = window.clone();
    let full_status = status.clone();
    full_mode.connect_clicked(move |_| {
        capture_full_screen(&full_app, &full_parent, &full_status);
    });

    modes.append(&area_mode);
    modes.append(&full_mode);
    content.append(&modes);

    content.append(&status);
    page.append(&content);

    let footer = GtkBox::new(Orientation::Horizontal, 0);
    footer.add_css_class("footer");
    footer.append(&Label::new(Some("Built to feel at home on Linux Mint")));

    let target = Label::new(Some("X11 FIRST"));
    target.add_css_class("target-badge");
    target.set_halign(Align::End);
    target.set_hexpand(true);
    footer.append(&target);
    page.append(&footer);

    window.set_child(Some(&page));
    Home { window, status }
}

fn mode_button(icon: &str, title: &str, description: &str) -> Button {
    let button = Button::new();
    button.add_css_class("mode-button");
    button.set_child(Some(&mode_card(icon, title, description)));
    button
}

fn mode_card(icon: &str, title: &str, description: &str) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("mode-card");
    card.set_hexpand(true);

    let icon_label = Label::new(Some(icon));
    icon_label.add_css_class("mode-icon");
    icon_label.set_halign(Align::Start);
    card.append(&icon_label);

    let title_label = Label::new(Some(title));
    title_label.add_css_class("mode-title");
    title_label.set_halign(Align::Start);
    card.append(&title_label);

    let description_label = Label::new(Some(description));
    description_label.add_css_class("mode-description");
    description_label.set_halign(Align::Start);
    card.append(&description_label);

    card
}

fn open_area_selector(app: &Application, parent: &ApplicationWindow, status: &Label) {
    let app = app.clone();
    let parent = parent.clone();
    let status = status.clone();
    let hidden_parent = parent.clone();
    after_home_hidden(&hidden_parent, move || {
        let screen = match capture::ScreenImage::capture_x11() {
            Ok(screen) => screen,
            Err(error) => {
                status.set_label(&error);
                reveal_home(&parent);
                return;
            }
        };

        let preview_app = app.clone();
        let preview_parent = parent.clone();
        let preview_status = status.clone();
        let cancel_parent = parent.clone();
        if let Err(error) = selector::open(
            &app,
            &parent,
            screen,
            move |crop| {
                let retake_app = preview_app.clone();
                let retake_parent = preview_parent.clone();
                let retake_status = preview_status.clone();
                show_preview(&preview_app, &preview_parent, crop, move || {
                    open_area_selector(&retake_app, &retake_parent, &retake_status)
                });
            },
            move || reveal_home(&cancel_parent),
        ) {
            status.set_label(&error);
            reveal_home(&parent);
        }
    });
}

fn capture_full_screen(app: &Application, parent: &ApplicationWindow, status: &Label) {
    let app = app.clone();
    let parent = parent.clone();
    let status = status.clone();
    let hidden_parent = parent.clone();
    after_home_hidden(&hidden_parent, move || {
        let screen = match capture::ScreenImage::capture_x11() {
            Ok(screen) => screen,
            Err(error) => {
                status.set_label(&error);
                reveal_home(&parent);
                return;
            }
        };

        let width = screen.width;
        let height = screen.height;
        let Some(crop) = screen.crop(0, 0, width, height) else {
            status.set_label("Could not prepare the full-screen capture.");
            reveal_home(&parent);
            return;
        };

        let retake_app = app.clone();
        let retake_parent = parent.clone();
        let retake_status = status.clone();
        show_preview(&app, &parent, crop, move || {
            capture_full_screen(&retake_app, &retake_parent, &retake_status);
        });
    });
}

fn after_home_hidden(window: &ApplicationWindow, action: impl FnOnce() + 'static) {
    window.set_visible(false);
    gtk::glib::timeout_add_local_once(CAPTURE_HIDE_DELAY, action);
}

fn reveal_home(window: &ApplicationWindow) {
    if !window.is_visible() {
        window.present();
    }
}

fn show_preview(
    app: &Application,
    parent: &ApplicationWindow,
    crop: capture::Crop,
    on_retake: impl Fn() + 'static,
) {
    let bytes = gtk::glib::Bytes::from_owned(crop.rgba);
    let texture = gdk::MemoryTexture::new(
        crop.width,
        crop.height,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        crop.width as usize * 4,
    );

    let window = ApplicationWindow::builder()
        .application(app)
        .transient_for(parent)
        .modal(true)
        .title("Capture preview")
        .default_width(720)
        .default_height(560)
        .build();
    let layout = GtkBox::new(Orientation::Vertical, 16);
    layout.add_css_class("preview-page");

    let heading = Label::new(Some("Your capture is ready"));
    heading.add_css_class("preview-title");
    heading.set_halign(Align::Start);
    layout.append(&heading);

    let picture = gtk::Picture::new();
    picture.set_paintable(Some(&texture));
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    picture.add_css_class("preview-image");
    layout.append(&picture);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    actions.set_halign(Align::End);
    let action_status = Label::new(Some(""));
    action_status.add_css_class("status");
    action_status.set_hexpand(true);
    action_status.set_halign(Align::Start);
    let retake = Button::with_label("Retake");
    let save = Button::with_label("Save as PNG");
    save.add_css_class("suggested-action");
    let copy = Button::with_label("Copy image");
    let close = Button::with_label("Done");
    actions.append(&action_status);
    actions.append(&retake);
    actions.append(&save);
    actions.append(&copy);
    actions.append(&close);
    layout.append(&actions);

    let save_dialog = gtk::FileChooserNative::new(
        Some("Save screenshot"),
        Some(&window),
        gtk::FileChooserAction::Save,
        Some("Save"),
        Some("Cancel"),
    );
    save_dialog.set_current_name("Snippit.png");
    let png_filter = gtk::FileFilter::new();
    png_filter.set_name(Some("PNG image"));
    png_filter.add_mime_type("image/png");
    png_filter.add_pattern("*.png");
    save_dialog.add_filter(&png_filter);

    let save_texture = texture.clone();
    let save_status = action_status.clone();
    save_dialog.connect_response(move |dialog, response| {
        if response != gtk::ResponseType::Accept {
            return;
        }

        let Some(file) = dialog.file() else {
            save_status.set_label("Could not read the selected save location.");
            return;
        };
        let Some(path) = file.path() else {
            save_status.set_label("Choose a local file location to save as PNG.");
            return;
        };
        let path = png_path(path);
        match save_texture.save_to_png(&path) {
            Ok(()) => save_status.set_label(&format!(
                "Saved to {}",
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("PNG image")
            )),
            Err(error) => save_status.set_label(&format!("Could not save PNG: {error}")),
        }
    });

    let dialog = save_dialog.clone();
    save.connect_clicked(move |_| dialog.show());

    let copy_texture = texture.clone();
    let copy_label = action_status.clone();
    copy.connect_clicked(move |_| {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_texture(&copy_texture);
            copy_label.set_label("Copied to clipboard");
        } else {
            copy_label.set_label("Clipboard is unavailable");
        }
    });

    let retake_window = window.clone();
    let on_retake = Rc::new(on_retake);
    let retake_action = on_retake.clone();
    retake.connect_clicked(move |_| {
        retake_window.close();
        retake_action();
    });

    let close_window = window.clone();
    close.connect_clicked(move |_| close_window.close());

    window.set_child(Some(&layout));
    reveal_home(parent);
    window.present();
}

fn png_path(mut path: std::path::PathBuf) -> std::path::PathBuf {
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        path.set_extension("png");
    }
    path
}

#[cfg(test)]
mod tests {
    use super::{CaptureMode, capture_mode, png_path};
    use std::path::PathBuf;

    #[test]
    fn capture_options_select_the_requested_mode() {
        assert_eq!(capture_mode(false, false, false), Ok(None));
        assert_eq!(
            capture_mode(true, false, false),
            Ok(Some(CaptureMode::Area))
        );
        assert_eq!(
            capture_mode(false, true, false),
            Ok(Some(CaptureMode::Fullscreen))
        );
    }

    #[test]
    fn capture_options_reject_conflicts_and_unexpected_arguments() {
        assert!(capture_mode(true, true, false).is_err());
        assert!(capture_mode(false, false, true).is_err());
    }

    #[test]
    fn png_path_adds_extension_when_missing() {
        assert_eq!(
            png_path(PathBuf::from("capture")),
            PathBuf::from("capture.png")
        );
    }

    #[test]
    fn png_path_replaces_non_png_extension() {
        assert_eq!(
            png_path(PathBuf::from("capture.jpg")),
            PathBuf::from("capture.png")
        );
    }

    #[test]
    fn png_path_preserves_png_extension_case_insensitively() {
        assert_eq!(
            png_path(PathBuf::from("capture.PNG")),
            PathBuf::from("capture.PNG")
        );
    }
}

fn load_styles() {
    let provider = CssProvider::new();
    provider.load_from_data(
        "
        * {
            font-family: Cantarell, sans-serif;
        }
        window {
            background: #10131b;
            color: #f3f5fa;
        }
        .page {
            background:
                radial-gradient(ellipse at 50% 40%, #222b3b 0%, #10131b 68%);
        }
        .header, .footer {
            padding: 22px 30px;
        }
        .brand {
            color: #f3f5fa;
            font-size: 19px;
            font-weight: 800;
            letter-spacing: 0.4px;
        }
        .platform-badge, .target-badge {
            color: #aab4c6;
            font-size: 10px;
            font-weight: 700;
            letter-spacing: 1.5px;
        }
        .platform-badge {
            background: #202633;
            border: 1px solid #30394a;
            border-radius: 999px;
            padding: 7px 11px;
        }
        .content {
            padding: 20px 30px;
        }
        .eyebrow {
            color: #9daac0;
            font-size: 10px;
            font-weight: 700;
            letter-spacing: 2.4px;
        }
        .title {
            color: #f3f5fa;
            font-size: 42px;
            font-weight: 800;
            letter-spacing: -1.5px;
        }
        .description {
            color: #aab4c6;
            font-size: 14px;
            line-height: 1.5;
        }
        .modes {
            margin-top: 12px;
        }
        .mode-card {
            min-width: 210px;
            padding: 20px;
            background: alpha(#202633, 0.78);
            border: 1px solid #343e51;
            border-radius: 16px;
        }
        .mode-button {
            background: transparent;
            border: none;
            box-shadow: none;
            padding: 0;
        }
        .mode-button:hover .mode-card {
            background: #283143;
            border-color: #766cf0;
        }
        .mode-icon {
            color: #a9a2ff;
            font-size: 24px;
        }
        .mode-title {
            color: #f3f5fa;
            font-size: 15px;
            font-weight: 700;
        }
        .mode-description {
            color: #aab4c6;
            font-size: 12px;
        }
        .status {
            color: #8793a7;
            font-size: 12px;
            margin-top: 2px;
        }
        .selector-toolbar {
            padding: 12px 14px;
            background: #171b25;
            border: 1px solid #414b60;
            border-radius: 14px;
        }
        .selector-instructions, .selector-dimensions {
            color: #f3f5fa;
            font-size: 12px;
        }
        .selector-dimensions {
            color: #aab4c6;
            min-width: 85px;
        }
        .preview-page {
            padding: 24px;
            background: #10131b;
        }
        .preview-title {
            color: #f3f5fa;
            font-size: 20px;
            font-weight: 700;
        }
        .preview-image {
            background: #202633;
            border: 1px solid #343e51;
            border-radius: 12px;
        }
        .footer {
            color: #8793a7;
            font-size: 11px;
        }
        ",
    );

    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
