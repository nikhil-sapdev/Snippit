use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Align, Application, Box as GtkBox, Button, DrawingArea, EventControllerKey,
    EventControllerMotion, GestureDrag, Label, Orientation, Overlay, Window, cairo, gdk,
    glib::Propagation, prelude::*,
};

use crate::capture::{Crop, ScreenImage};

const MIN_SELECTION: f64 = 8.0;
const HANDLE_HIT_RADIUS: f64 = 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn from_points(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            x: x1.min(x2),
            y: y1.min(y2),
            width: (x2 - x1).abs(),
            height: (y2 - y1).abs(),
        }
    }

    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DragMode {
    New,
    Move,
    Resize {
        left: bool,
        right: bool,
        top: bool,
        bottom: bool,
    },
}

struct SelectionState {
    rect: Option<Rect>,
    drag_mode: DragMode,
    drag_start: (f64, f64),
    drag_base: Option<Rect>,
}

impl Default for SelectionState {
    fn default() -> Self {
        Self {
            rect: None,
            drag_mode: DragMode::New,
            drag_start: (0.0, 0.0),
            drag_base: None,
        }
    }
}

impl SelectionState {
    fn begin_drag(&mut self, x: f64, y: f64) {
        self.drag_start = (x, y);
        self.drag_base = self.rect;
        self.drag_mode = self
            .rect
            .map(|rect| hit_test(rect, x, y))
            .unwrap_or(DragMode::New);
        if matches!(self.drag_mode, DragMode::New) {
            self.rect = Some(Rect::from_points(x, y, x, y));
        }
    }

    fn update_drag(&mut self, dx: f64, dy: f64, bounds: (f64, f64)) {
        let (start_x, start_y) = self.drag_start;
        self.rect = match (self.drag_mode, self.drag_base) {
            (DragMode::New, _) => Some(Rect::from_points(
                start_x.clamp(0.0, bounds.0),
                start_y.clamp(0.0, bounds.1),
                (start_x + dx).clamp(0.0, bounds.0),
                (start_y + dy).clamp(0.0, bounds.1),
            )),
            (DragMode::Move, Some(base)) => Some(Rect {
                x: (base.x + dx).clamp(0.0, (bounds.0 - base.width).max(0.0)),
                y: (base.y + dy).clamp(0.0, (bounds.1 - base.height).max(0.0)),
                ..base
            }),
            (
                DragMode::Resize {
                    left,
                    right,
                    top,
                    bottom,
                },
                Some(base),
            ) => {
                let mut x1 = base.x;
                let mut x2 = base.x + base.width;
                let mut y1 = base.y;
                let mut y2 = base.y + base.height;
                if left {
                    x1 = (base.x + dx).clamp(0.0, x2 - MIN_SELECTION);
                }
                if right {
                    x2 = (base.x + base.width + dx).clamp(x1 + MIN_SELECTION, bounds.0);
                }
                if top {
                    y1 = (base.y + dy).clamp(0.0, y2 - MIN_SELECTION);
                }
                if bottom {
                    y2 = (base.y + base.height + dy).clamp(y1 + MIN_SELECTION, bounds.1);
                }
                Some(Rect::from_points(x1, y1, x2, y2))
            }
            _ => self.rect,
        };
    }
}

pub fn open(
    app: &Application,
    parent: &gtk::ApplicationWindow,
    screen: ScreenImage,
    on_capture: impl Fn(Crop) + 'static,
    on_cancel: impl Fn() + 'static,
) -> Result<(), String> {
    let screen = Rc::new(screen);
    let state = Rc::new(RefCell::new(SelectionState::default()));
    let window = Window::builder()
        .application(app)
        .title("Select a region")
        .decorated(false)
        .build();
    let scale_factor = parent.scale_factor().max(1) as usize;
    window.set_default_size(
        (screen.width / scale_factor) as i32,
        (screen.height / scale_factor) as i32,
    );

    let overlay = Overlay::new();
    let canvas = DrawingArea::new();
    canvas.set_hexpand(true);
    canvas.set_vexpand(true);
    canvas.set_focusable(true);
    canvas.set_cursor_from_name(Some("crosshair"));

    let stride = screen.width as i32 * 4;
    let surface = cairo::ImageSurface::create_for_data(
        screen.cairo_pixels().to_vec(),
        cairo::Format::ARgb32,
        screen.width as i32,
        screen.height as i32,
        stride,
    )
    .map(Rc::new)
    .map_err(|error| format!("Could not prepare the screen preview: {error}"))?;

    let draw_state = state.clone();
    let draw_surface = surface.clone();
    let image_width = screen.width as f64;
    let image_height = screen.height as f64;
    canvas.set_draw_func(move |_, context, width, height| {
        let scale_x = width as f64 / image_width;
        let scale_y = height as f64 / image_height;
        context.scale(scale_x, scale_y);
        let _ = context.set_source_surface(&*draw_surface, 0.0, 0.0);
        let _ = context.paint();

        context.set_source_rgba(0.02, 0.03, 0.06, 0.58);
        context.paint().ok();

        if let Some(rect) = draw_state.borrow().rect {
            context.save().ok();
            context.rectangle(
                rect.x / scale_x,
                rect.y / scale_y,
                rect.width / scale_x,
                rect.height / scale_y,
            );
            context.clip();
            let _ = context.set_source_surface(&*draw_surface, 0.0, 0.0);
            let _ = context.paint();
            context.restore().ok();

            draw_selection(context, rect, scale_x, scale_y);
        }
    });
    overlay.set_child(Some(&canvas));

    let toolbar = GtkBox::new(Orientation::Horizontal, 12);
    toolbar.add_css_class("selector-toolbar");
    toolbar.set_halign(Align::Center);
    toolbar.set_valign(Align::Start);
    toolbar.set_margin_top(24);

    let instructions = Label::new(Some("Drag to select · adjust the handles"));
    instructions.add_css_class("selector-instructions");
    let dimensions = Label::new(Some("Esc to cancel"));
    dimensions.add_css_class("selector-dimensions");

    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("flat");
    let capture = Button::with_label("Capture");
    capture.add_css_class("suggested-action");
    toolbar.append(&instructions);
    toolbar.append(&dimensions);
    toolbar.append(&cancel);
    toolbar.append(&capture);
    overlay.add_overlay(&toolbar);

    window.set_child(Some(&overlay));

    let drag = GestureDrag::new();
    drag.set_button(1);
    let begin_state = state.clone();
    let draw_canvas = canvas.clone();
    drag.connect_drag_begin(move |_, x, y| {
        begin_state.borrow_mut().begin_drag(x, y);
        draw_canvas.queue_draw();
    });
    let update_state = state.clone();
    let update_canvas = canvas.clone();
    let dimensions_label = dimensions.clone();
    let image_width_for_drag = screen.width as f64;
    let image_height_for_drag = screen.height as f64;
    drag.connect_drag_update(move |_, dx, dy| {
        let bounds = (update_canvas.width() as f64, update_canvas.height() as f64);
        update_state.borrow_mut().update_drag(dx, dy, bounds);
        if let Some(rect) = update_state.borrow().rect {
            let scale_x = image_width_for_drag / bounds.0.max(1.0);
            let scale_y = image_height_for_drag / bounds.1.max(1.0);
            dimensions_label.set_label(&format!(
                "{:.0} × {:.0} px",
                rect.width * scale_x,
                rect.height * scale_y
            ));
        }
        update_canvas.queue_draw();
    });
    canvas.add_controller(drag);

    let motion = EventControllerMotion::new();
    let motion_state = state.clone();
    let cursor_canvas = canvas.clone();
    motion.connect_motion(move |_, x, y| {
        if let Some(rect) = motion_state.borrow().rect {
            let cursor = match hit_test(rect, x, y) {
                DragMode::Resize {
                    left: true,
                    top: true,
                    ..
                }
                | DragMode::Resize {
                    right: true,
                    bottom: true,
                    ..
                } => "nwse-resize",
                DragMode::Resize {
                    left: true,
                    bottom: true,
                    ..
                }
                | DragMode::Resize {
                    right: true,
                    top: true,
                    ..
                } => "nesw-resize",
                DragMode::Resize {
                    left: true,
                    right: true,
                    ..
                } => "ew-resize",
                DragMode::Resize {
                    top: true,
                    bottom: true,
                    ..
                } => "ns-resize",
                DragMode::Resize { left: true, .. } | DragMode::Resize { right: true, .. } => {
                    "ew-resize"
                }
                DragMode::Resize { top: true, .. } | DragMode::Resize { bottom: true, .. } => {
                    "ns-resize"
                }
                DragMode::Move => "move",
                DragMode::New => "crosshair",
                DragMode::Resize { .. } => "crosshair",
            };
            cursor_canvas.set_cursor_from_name(Some(cursor));
        }
    });
    canvas.add_controller(motion);

    let key_controller = EventControllerKey::new();
    let cancel_window = window.clone();
    key_controller.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            cancel_window.close();
            Propagation::Stop
        } else {
            Propagation::Proceed
        }
    });
    window.add_controller(key_controller);

    let cancelled = Rc::new(Cell::new(true));
    let cancel_flag = cancelled.clone();
    window.connect_close_request(move |_| {
        if cancel_flag.get() {
            on_cancel();
        }
        Propagation::Proceed
    });

    let cancel_window = window.clone();
    cancel.connect_clicked(move |_| cancel_window.close());

    let capture_window = window.clone();
    let capture_state = state.clone();
    let capture_screen = screen.clone();
    let capture_canvas = canvas.clone();
    let capture_dimensions = dimensions.clone();
    capture.connect_clicked(move |_| {
        let bounds = (
            capture_canvas.width().max(1) as f64,
            capture_canvas.height().max(1) as f64,
        );
        let Some(rect) = capture_state.borrow().rect else {
            capture_dimensions.set_label("Select an area first");
            return;
        };
        if rect.width < MIN_SELECTION || rect.height < MIN_SELECTION {
            capture_dimensions.set_label("Make the selection larger");
            return;
        }

        let x = (rect.x * capture_screen.width as f64 / bounds.0)
            .floor()
            .max(0.0) as usize;
        let y = (rect.y * capture_screen.height as f64 / bounds.1)
            .floor()
            .max(0.0) as usize;
        let right = ((rect.x + rect.width) * capture_screen.width as f64 / bounds.0)
            .ceil()
            .min(capture_screen.width as f64) as usize;
        let bottom = ((rect.y + rect.height) * capture_screen.height as f64 / bounds.1)
            .ceil()
            .min(capture_screen.height as f64) as usize;

        if let Some(crop) = capture_screen.crop(x, y, right - x, bottom - y) {
            cancelled.set(false);
            capture_window.close();
            on_capture(crop);
        } else {
            capture_dimensions.set_label("Could not crop that selection");
        }
    });

    window.present();
    window.fullscreen();
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(&canvas));
    Ok(())
}

fn hit_test(rect: Rect, x: f64, y: f64) -> DragMode {
    let right_x = rect.x + rect.width;
    let bottom_y = rect.y + rect.height;
    let handles = [
        (rect.x, rect.y, true, false, true, false),
        (rect.x + rect.width / 2.0, rect.y, false, false, true, false),
        (right_x, rect.y, false, true, true, false),
        (
            rect.x,
            rect.y + rect.height / 2.0,
            true,
            false,
            false,
            false,
        ),
        (
            right_x,
            rect.y + rect.height / 2.0,
            false,
            true,
            false,
            false,
        ),
        (rect.x, bottom_y, true, false, false, true),
        (
            rect.x + rect.width / 2.0,
            bottom_y,
            false,
            false,
            false,
            true,
        ),
        (right_x, bottom_y, false, true, false, true),
    ];
    if let Some((_, _, left, right, top, bottom)) = handles
        .into_iter()
        .find(|(handle_x, handle_y, ..)| (x - handle_x).hypot(y - handle_y) <= HANDLE_HIT_RADIUS)
    {
        return DragMode::Resize {
            left,
            right,
            top,
            bottom,
        };
    }

    if x >= rect.x
        && x <= right_x
        && ((y - rect.y).abs() <= HANDLE_HIT_RADIUS || (y - bottom_y).abs() <= HANDLE_HIT_RADIUS)
    {
        return DragMode::Resize {
            left: false,
            right: false,
            top: (y - rect.y).abs() <= (y - bottom_y).abs(),
            bottom: (y - bottom_y).abs() < (y - rect.y).abs(),
        };
    }
    if y >= rect.y
        && y <= bottom_y
        && ((x - rect.x).abs() <= HANDLE_HIT_RADIUS || (x - right_x).abs() <= HANDLE_HIT_RADIUS)
    {
        return DragMode::Resize {
            left: (x - rect.x).abs() <= (x - right_x).abs(),
            right: (x - right_x).abs() < (x - rect.x).abs(),
            top: false,
            bottom: false,
        };
    }
    if rect.contains(x, y) {
        DragMode::Move
    } else {
        DragMode::New
    }
}

fn draw_selection(context: &cairo::Context, rect: Rect, scale_x: f64, scale_y: f64) {
    let x = rect.x / scale_x;
    let y = rect.y / scale_y;
    let width = rect.width / scale_x;
    let height = rect.height / scale_y;

    context.set_line_width(2.0);
    context.set_source_rgb(0.67, 0.64, 1.0);
    context.rectangle(x, y, width, height);
    context.stroke().ok();

    for (handle_x, handle_y) in [
        (x, y),
        (x + width / 2.0, y),
        (x + width, y),
        (x, y + height / 2.0),
        (x + width, y + height / 2.0),
        (x, y + height),
        (x + width / 2.0, y + height),
        (x + width, y + height),
    ] {
        context.arc(handle_x, handle_y, 5.0, 0.0, std::f64::consts::TAU);
        context.set_source_rgb(0.96, 0.96, 1.0);
        context.fill_preserve().ok();
        context.set_source_rgb(0.48, 0.43, 0.98);
        context.set_line_width(1.5);
        context.stroke().ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_drag_creates_positive_rectangle() {
        assert_eq!(
            Rect::from_points(80.0, 70.0, 10.0, 20.0),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 70.0,
                height: 50.0,
            }
        );
    }

    #[test]
    fn dragging_corner_resizes_and_keeps_minimum_size() {
        let mut state = SelectionState {
            rect: Some(Rect {
                x: 20.0,
                y: 20.0,
                width: 40.0,
                height: 40.0,
            }),
            ..Default::default()
        };
        state.begin_drag(20.0, 20.0);
        state.update_drag(50.0, 50.0, (200.0, 200.0));

        assert_eq!(
            state.rect,
            Some(Rect {
                x: 52.0,
                y: 52.0,
                width: MIN_SELECTION,
                height: MIN_SELECTION,
            })
        );
    }

    #[test]
    fn dragging_inside_selection_moves_it() {
        let mut state = SelectionState {
            rect: Some(Rect {
                x: 20.0,
                y: 20.0,
                width: 40.0,
                height: 40.0,
            }),
            ..Default::default()
        };
        state.begin_drag(40.0, 40.0);
        state.update_drag(10.0, 15.0, (100.0, 100.0));

        assert_eq!(
            state.rect,
            Some(Rect {
                x: 30.0,
                y: 35.0,
                width: 40.0,
                height: 40.0,
            })
        );
    }

    #[test]
    fn clicking_outside_selection_starts_a_new_selection() {
        let rect = Rect {
            x: 100.0,
            y: 100.0,
            width: 80.0,
            height: 60.0,
        };
        assert!(matches!(hit_test(rect, 20.0, 20.0), DragMode::New));
    }
}
