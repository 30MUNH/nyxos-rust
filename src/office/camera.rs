use super::world::{ROOMS, Room};
use eframe::egui::{self, Key, PointerButton, Pos2, Rect};
use glam::{Mat4, Quat, Vec3, vec3 as v};

const FOV: f32 = std::f32::consts::PI / 6.;
fn fit(radius: f32, aspect: f32) -> f32 {
    let half = ((FOV / 2.).tan() * aspect.min(1.)).atan();
    radius / half.sin()
}

pub struct Camera {
    yaw: f32,
    pitch: f32,
    distance: f32,
    focus: Vec3,
    target: Vec3,
    wanted: f32,
    aspect: f32,
    home: bool,
    bottom: f32,
    offset: Vec3,
    center: Vec3,
    pub room_index: Option<usize>,
}
impl Default for Camera {
    fn default() -> Self {
        let target = v(30., 0.6, 12.);
        Self {
            yaw: 0.44,
            pitch: 0.83,
            distance: 0.,
            focus: target,
            target,
            wanted: 0.,
            aspect: 1.,
            home: true,
            bottom: 0.,
            offset: Vec3::ZERO,
            center: Vec3::ZERO,
            room_index: None,
        }
    }
}
impl Camera {
    pub fn reset(&mut self) {
        self.home = true;
        self.room_index = None;
        self.offset = Vec3::ZERO;
        self.yaw = 0.44;
        self.pitch = 0.83;
        self.target = v(30., 0.6, 12.);
    }
    pub fn room(&mut self, room: Room) {
        self.home = false;
        self.room_index = ROOMS.iter().position(|r| r.center == room.center);
        self.target = room.center + v(0., 0.6, 0.3);
        self.pitch = 0.82;
        self.wanted = fit(room.width.hypot(room.depth) * 0.5 + 1.5, self.aspect) * 0.93;
    }
    pub fn follow(&mut self, p: Vec3) {
        self.home = false;
        self.room_index = None;
        self.target = v(p.x, 1., p.z);
        self.pitch = 1.02;
        self.wanted = fit(3.45, self.aspect) * (1. - self.bottom);
    }
    pub fn moving(&self) -> bool {
        self.center.distance(self.offset) > 0.0002
            || self.focus.distance(self.target) > 0.01
            || (self.wanted - self.distance).abs() > 0.01
    }
    // Fit the projected floor, including perspective foreshortening. A bounding
    // sphere left wide margins on desktop and clipped corners in narrow splits.
    fn fit_floor(&mut self) {
        let scale = (1. - self.bottom) / (FOV * 0.5).tan();
        let project = |distance: f32| {
            let mut lo = glam::Vec2::splat(f32::INFINITY);
            let mut hi = -lo;
            for x in [-30.3, 30.3] {
                for z in [-12.3, 12.3] {
                    let p = Quat::from_rotation_y(-self.yaw) * v(x, -0.3, z);
                    let depth = distance - p.z * self.pitch.sin() - p.y * self.pitch.cos();
                    let xy = glam::vec2(
                        p.x / self.aspect,
                        p.y * self.pitch.sin() - p.z * self.pitch.cos(),
                    ) * (scale / depth);
                    lo = lo.min(xy);
                    hi = hi.max(xy);
                }
            }
            ((hi - lo) * 0.5, (hi + lo) * 0.5)
        };
        let (mut near, mut far) = (32., 300.);
        for _ in 0..12 {
            let mid = (near + far) * 0.5;
            let (extent, _) = project(mid);
            if extent.x > 0.86 || extent.y > (1. - self.bottom) * 0.83 {
                near = mid;
            } else {
                far = mid;
            }
        }
        self.wanted = far;
        self.offset = -project(far).1.extend(0.);
    }
    fn matrix(&self) -> Mat4 {
        let direction = v(
            self.yaw.sin() * self.pitch.sin(),
            self.pitch.cos(),
            self.yaw.cos() * self.pitch.sin(),
        );
        Mat4::from_translation(Vec3::Y * self.bottom + self.center)
            * Mat4::from_scale(v(1. - self.bottom, 1. - self.bottom, 1.))
            * Mat4::perspective_rh_gl(FOV, self.aspect, 0.3, 440.)
            * Mat4::look_at_rh(self.focus + direction * self.distance, self.focus, Vec3::Y)
    }
    fn pan(&mut self, x: f32, z: f32) {
        self.target += Quat::from_rotation_y(self.yaw) * v(x, 0., z);
        self.target = self.target.clamp(v(-12., 0., -8.), v(72., 2., 34.));
    }
    fn keyboard(&mut self, i: &egui::InputState) -> bool {
        if i.modifiers.command || i.modifiers.alt || i.modifiers.ctrl {
            return false;
        }
        let key = |k| i.key_pressed(k);
        if key(Key::Home) || key(Key::Num0) {
            self.reset();
            return true;
        }
        for (n, k) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if key(k) {
                self.room(ROOMS[n]);
                return true;
            }
        }
        let shift = i.modifiers.shift;
        let amount = 0.08 * self.distance;
        let action = |a, b| key(a) || (shift && key(b));
        if action(Key::W, Key::ArrowUp) {
            self.pan(0., -amount)
        } else if action(Key::S, Key::ArrowDown) {
            self.pan(0., amount)
        } else if action(Key::A, Key::ArrowLeft) {
            self.pan(-amount, 0.)
        } else if action(Key::D, Key::ArrowRight) {
            self.pan(amount, 0.)
        } else if key(Key::Q) || key(Key::ArrowLeft) {
            self.yaw += 0.12
        } else if key(Key::E) || key(Key::ArrowRight) {
            self.yaw -= 0.12
        } else if key(Key::ArrowUp) {
            self.pitch -= 0.08
        } else if key(Key::ArrowDown) {
            self.pitch += 0.08
        } else if key(Key::Plus) || key(Key::Equals) {
            self.wanted *= 0.85
        } else if key(Key::Minus) {
            self.wanted /= 0.85
        } else {
            return false;
        }
        self.home = false;
        self.room_index = None;
        true
    }
    pub fn navigate(
        &mut self,
        r: &egui::Response,
        reduced: bool,
        bottom_inset: f32,
    ) -> (Mat4, bool) {
        let rect = r.rect;
        let bottom = (bottom_inset / rect.height()).clamp(0., 0.55);
        let aspect = rect.aspect_ratio().max(0.1);
        if self.home
            && (self.wanted == 0.
                || bottom != self.bottom
                || aspect != self.aspect
                || self.offset == Vec3::ZERO)
        {
            self.bottom = bottom;
            self.aspect = aspect;
            self.fit_floor();
        }
        self.bottom = bottom;
        self.aspect = aspect;
        // A running agent can be selected before the first overview frame.
        if self.distance == 0. {
            self.distance = self.wanted;
            self.focus = self.target;
            self.center = self.offset;
        }
        let pixels = 2. * self.distance * (FOV * 0.5).tan() / (rect.height() * (1. - self.bottom));
        let (shift, scroll, dt) = r
            .ctx
            .input(|i| (i.modifiers.shift, i.smooth_scroll_delta, i.stable_dt));
        let mut manual = false;
        if r.dragged() {
            self.room_index = None;
            let delta = r.drag_delta();
            if shift
                || r.dragged_by(PointerButton::Secondary)
                || r.dragged_by(PointerButton::Middle)
            {
                self.pan(-delta.x * pixels, -delta.y * pixels / self.pitch.cos());
            } else {
                self.yaw -= delta.x * 0.004;
                self.pitch -= delta.y * 0.0035;
            }
            self.home = false;
            manual = true;
        }
        if r.hovered() && scroll.length_sq() > 0. {
            self.room_index = None;
            if shift || scroll.x.abs() > scroll.y.abs() {
                self.pan(
                    -pixels * if scroll.x != 0. { scroll.x } else { scroll.y },
                    0.,
                );
            } else {
                self.wanted *= (-scroll.y * 0.0012).exp()
            }
            self.home = false;
            manual = true;
        }
        if !r.ctx.egui_wants_keyboard_input() && r.ctx.input(|i| self.keyboard(i)) {
            manual = true
        }
        if !self.home {
            self.offset = Vec3::ZERO;
        }
        if self.home && manual {
            self.fit_floor();
        }
        self.yaw = self.yaw.clamp(-1.15, 1.15);
        self.pitch = self.pitch.clamp(0.4, 1.12);
        self.wanted = self.wanted.clamp(10., 300.);
        let k = if reduced { 1. } else { 1. - (-dt * 12.).exp() };
        self.center = self.center.lerp(self.offset, k);
        self.focus = self.focus.lerp(self.target, k);
        self.distance *= (self.wanted / self.distance).powf(k);
        if !self.moving() {
            self.focus = self.target;
            self.distance = self.wanted;
            self.center = self.offset;
        }
        (self.matrix(), manual)
    }
}
pub fn floor_room(matrix: Mat4, rect: Rect, point: Pos2) -> Option<Room> {
    let ndc = (point - rect.center()) / rect.size() * 2.;
    let ray = matrix.inverse();
    let a = ray.project_point3(v(ndc.x, -ndc.y, -1.));
    let b = ray.project_point3(v(ndc.x, -ndc.y, 1.));
    let hit = a + (b - a) * ((0.3 - a.y) / (b.y - a.y));
    ROOMS.iter().copied().find(|r| r.contains(hit))
}
pub fn screen(camera: Mat4, rect: Rect, point: Vec3) -> Pos2 {
    let p = camera.project_point3(point);
    if !(0.0..=1.).contains(&p.z) {
        return egui::pos2(-500., -500.);
    }
    rect.center() + egui::vec2(p.x * rect.width() / 2., -p.y * rect.height() / 2.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_fits_the_visible_floor_in_office_and_split() {
        for (width, height, inset) in [
            (1102., 824., 142.),
            (607., 824., 0.),
            (1470., 1010., 142.),
            (400., 525., 0.),
            (830., 524., 230.),
        ] {
            let mut camera = Camera {
                bottom: inset / height,
                aspect: width / height,
                ..Default::default()
            };
            camera.fit_floor();
            camera.center = camera.offset;
            camera.distance = camera.wanted;
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height));
            let mut floor = Rect::NOTHING;
            for x in [-0.3, 60.3] {
                for z in [-0.3, 24.3] {
                    floor.extend_with(screen(camera.matrix(), rect, v(x, 0.3, z)));
                }
            }
            assert!(
                rect.contains_rect(floor) && floor.bottom() < height - inset,
                "{floor:?}"
            );
            if width <= 1470. && height >= 800. {
                assert!(
                    (0.82..=0.88).contains(&(floor.width() / width)),
                    "{floor:?}"
                );
            }
        }
    }
}
