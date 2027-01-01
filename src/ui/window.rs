use super::*;
use egui::{CursorIcon, PointerButton, Pos2, Rect, ResizeDirection, Sense, Stroke, Ui, vec2};

pub(super) const HEIGHT: f32 = 56.;

pub(super) fn fullscreen(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

fn toggle_maximized(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

// Register the drag surface first so the controls above it keep their clicks.
pub(super) fn title_bar(ui: &mut Ui) {
    let mut bar = ui.clip_rect();
    bar.set_height(HEIGHT);
    let drag = ui.interact(
        bar,
        ui.scope_id().with("window-title"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        if fullscreen(ui.ctx()) {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(false));
        } else {
            toggle_maximized(ui.ctx());
        }
    } else if drag.drag_started_by(PointerButton::Primary) && !fullscreen(ui.ctx()) {
        native_drag(ui.ctx(), ViewportCommand::StartDrag);
    }
}

fn native_drag(ctx: &egui::Context, command: ViewportCommand) {
    // The window manager can consume the release event. Let egui accept the next drag.
    ctx.stop_dragging();
    ctx.send_viewport_cmd(command);
}

#[derive(Clone, Copy)]
enum Control {
    Close,
    Minimize,
    Maximize,
}

impl Control {
    fn symbol(self, painter: &egui::Painter, center: Pos2, restore: bool) {
        let ink = Color32::from_black_alpha(170);
        let stroke = Stroke::new(1.35f32, ink);
        let line = |delta: egui::Vec2| {
            painter.line_segment([center - delta, center + delta], stroke);
        };
        match self {
            Self::Close => {
                line(vec2(2.6, 2.6));
                line(vec2(2.6, -2.6));
            }
            Self::Minimize => line(vec2(3.4, 0.)),
            Self::Maximize => {
                // Opposing wedges point inward when restoring the window.
                for sign in [-1., 1.] {
                    let tip = center + vec2(sign, sign) * if restore { 0.65 } else { 3.1 };
                    let length = sign * if restore { -3.55 } else { 4.65 };
                    painter.add(egui::Shape::convex_polygon(
                        vec![tip, tip - vec2(length, 0.), tip - vec2(0., length)],
                        ink,
                        Stroke::NONE,
                    ));
                }
            }
        }
    }
}

pub(super) fn controls(ui: &mut Ui) {
    let full = fullscreen(ui.ctx());
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let green_label = if full {
        t!("Leave full screen  ·  F11", "Thoát toàn màn hình  ·  F11")
    } else if maximized {
        t!("Restore window size", "Khôi phục kích thước cửa sổ")
    } else {
        t!(
            "Maximize window  ·  F11 for full screen",
            "Phóng to cửa sổ  ·  F11 để toàn màn hình"
        )
    };
    let buttons = [
        (
            Control::Close,
            Color32::from_rgb(255, 95, 87),
            t!("Close window", "Đóng cửa sổ"),
        ),
        (
            Control::Minimize,
            Color32::from_rgb(255, 189, 46),
            t!("Minimize window", "Thu nhỏ cửa sổ"),
        ),
        (
            Control::Maximize,
            Color32::from_rgb(40, 200, 64),
            green_label,
        ),
    ];
    let (id, group) = ui.allocate_space(vec2(64., 32.));
    let hover = ui.rect_contains_pointer(group);
    let active = hover || ui.input(|i| i.focused);
    for (index, (control, color, label)) in buttons.into_iter().enumerate() {
        let center = group.left_center() + vec2(10. + 21. * index as f32, 0.);
        let hit = Rect::from_center_size(center, vec2(21., 26.));
        let response = ui.interact(hit, id.with(index), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let fill = if !active {
            Color32::from_gray(102)
        } else if response.is_pointer_button_down_on() {
            color.gamma_multiply(0.76)
        } else {
            color
        };
        let painter = ui.painter();
        painter.circle_filled(center, 6.5, fill);
        if response.has_focus() {
            painter.circle_stroke(center, 8.5, Stroke::new(1.2f32, ACCENT));
        }
        if hover || response.has_focus() {
            control.symbol(painter, center, full || maximized);
        }
        if response.on_hover_text(label).clicked() {
            match control {
                Control::Close => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                Control::Minimize => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                Control::Maximize if full => ui
                    .ctx()
                    .send_viewport_cmd(ViewportCommand::Fullscreen(false)),
                Control::Maximize => toggle_maximized(ui.ctx()),
            }
        }
    }
}

// Frameless windows need explicit native resize handles, including over the GL view.
pub(super) fn resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) || fullscreen(ctx) {
        return;
    }
    let screen = ctx.content_rect();
    let ui = Ui::new(
        ctx.clone(),
        egui::Id::unique("window-edges"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(screen),
    );
    // The window clips the outer half of each handle.
    let corner = egui::Vec2::splat(22.);
    let horizontal = vec2(screen.width() - corner.x, 10.);
    let vertical = vec2(10., screen.height() - corner.y);
    use ResizeDirection::*;
    for (direction, center, size) in [
        (North, screen.center_top(), horizontal),
        (South, screen.center_bottom(), horizontal),
        (West, screen.left_center(), vertical),
        (East, screen.right_center(), vertical),
        (NorthWest, screen.left_top(), corner),
        (NorthEast, screen.right_top(), corner),
        (SouthWest, screen.left_bottom(), corner),
        (SouthEast, screen.right_bottom(), corner),
    ] {
        let cursor = match direction {
            North | South => CursorIcon::ResizeVertical,
            West | East => CursorIcon::ResizeHorizontal,
            NorthWest | SouthEast => CursorIcon::ResizeNwSe,
            NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        };
        let rect = Rect::from_center_size(center, size).intersect(screen);
        let handle = ui
            .interact(rect, ui.scope_id().with(direction as u8), Sense::drag())
            .on_hover_cursor(cursor);
        if handle.drag_started_by(PointerButton::Primary) {
            native_drag(ctx, ViewportCommand::BeginResize(direction));
        }
    }
}
