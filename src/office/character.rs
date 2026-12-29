use super::mesh::Mesh;
use crate::model::{Status, Work};
use glam::{Mat4, Vec3, vec3 as v};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Overview,
    Room,
    Close,
}
impl Detail {
    pub fn for_height(pixels: f32) -> Self {
        if pixels < 32. {
            Self::Overview
        } else if pixels < 72. {
            Self::Room
        } else {
            Self::Close
        }
    }
}
#[derive(PartialEq)]
pub struct Actor<'a> {
    pub seat: Vec3,
    pub route: &'a [[f32; 2]],
    pub south: bool,
    pub color: u32,
    pub index: usize,
    pub time: f32,
    pub elapsed: f32,
    pub status: Option<Status>,
    pub work: Work,
    pub vip: bool,
}
#[derive(Clone, Copy)]
pub struct Pose {
    root: Mat4,
    walking: bool,
    step: f32,
    t: f32,
}
impl Pose {
    pub fn top(self) -> Vec3 {
        self.root.transform_point3(v(0., 1.83, 0.))
    }
}

// Solve the midpoint of two equal length links in a local bend plane.
fn joint(a: Vec3, b: Vec3, direction: Vec3, length: f32) -> Vec3 {
    let axis = (b - a).normalize_or_zero();
    let bend = (direction - axis * direction.dot(axis)).normalize_or_zero();
    (a + b) * 0.5
        + bend
            * (length * length - 0.25 * a.distance_squared(b))
                .max(0.)
                .sqrt()
}
fn arm(m: &mut Mesh, a: Vec3, b: Vec3, c: Vec3, width: f32, cloth: u32, skin: u32) {
    m.limb(a, b, width, cloth);
    m.ball(b, Vec3::splat(width), cloth);
    m.limb(b, c, width * 0.85, cloth);
    m.ball(c, Vec3::splat(width * 0.94), skin);
}
pub fn pose(actor: &Actor<'_>) -> Pose {
    let Actor {
        seat,
        route,
        south,
        time,
        index,
        elapsed,
        ..
    } = *actor;
    let working = actor.status == Some(Status::Running);
    let t = if working && time > 0. {
        time + index as f32 * 1.7
    } else {
        0.
    };
    let mut remaining = if working && time > 0. {
        elapsed * 12.
    } else {
        f32::INFINITY
    };
    let mut origin = seat;
    let mut yaw = if south { PI } else { 0. };
    let mut walking = false;
    for leg in route.windows(2) {
        let a = super::world::position(leg[0]);
        let b = super::world::position(leg[1]);
        let dir = b - a;
        let length = dir.length();
        if remaining < length {
            origin = a.lerp(b, remaining / length);
            yaw = (-dir.x).atan2(-dir.z);
            walking = true;
            break;
        }
        remaining -= length;
    }
    let step = elapsed * TAU * 2.2;
    let bob = if walking {
        step.sin().abs() * 0.075
    } else {
        (t * 2.4).sin() * 0.027
    };
    let p = origin + v(0., if walking { 1.02 } else { 0.78 } + bob, 0.);
    let root = Mat4::from_translation(p)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_scale(Vec3::splat(0.82));
    Pose {
        root,
        walking,
        step,
        t,
    }
}

pub fn draw(m: &mut Mesh, actor: &Actor<'_>, pose: Pose, detail: Detail, role: &str) {
    let Actor {
        seat,
        south,
        index,
        color,
        work,
        vip,
        ..
    } = *actor;
    let Pose {
        root,
        walking,
        step,
        t,
    } = pose;
    let working = actor.status == Some(Status::Running);
    let waiting = actor.status == Some(Status::Waiting);
    let close = detail == Detail::Close;
    let small = detail == Detail::Overview;
    if working && !walking && !small {
        super::world::active_screen(m, seat, south, color, t)
    }
    let at = |x, y, z| root.transform_point3(v(x, y, z));
    let skin = [0xf6c09a, 0xd99973, 0xffd3aa, 0xae7155, 0xf2b694][index % 5];
    let hair = [0x2f2431, 0x392522, 0x573738, 0x1e2030, 0x613846][index % 5];
    let coat = if role == "lead" { 0x263750 } else { color };
    let shade = at(0., 0., 0.);
    m.ball(v(shade.x, 0.322, shade.z), v(1.15, 0.026, 0.87), 0x393545);
    m.item(
        root * Mat4::from_translation(v(0., 0.39, 0.)) * Mat4::from_scale(v(0.68, 0.99, 0.52)),
        coat,
        0.,
        true,
    );
    if vip && close {
        m.ball(at(0.21, 0.54, -0.21), Vec3::splat(0.12), 0xfadb7b);
    }
    let head = root
        * Mat4::from_translation(v(0., 1.12, if working { -0.11 } else { -0.04 }))
        * Mat4::from_rotation_y((t * 1.2).sin() * if working { 0.08 } else { 0.31 });
    let face = |x, y, z| head.transform_point3(v(x, y, z));
    m.ball(face(0., 0., 0.), v(0.81, 0.82, 0.76), skin);
    m.ball(face(0., 0.22, 0.05), v(0.88, 0.58, 0.84), hair);
    if !small {
        m.ball(face(0., 0.05, 0.23), v(0.85, 0.64, 0.54), hair);
    }
    if close && index % 3 == 0 {
        m.ball(face(0., 0.46, 0.24), Vec3::splat(0.39), hair);
    }
    if close {
        m.ball(face(0., -0.21, -0.413), v(0.11, 0.025, 0.026), 0x804739);
        match role {
            "lead" => {
                m.limb(at(0., 0.76, -0.24), at(0., 0.29, -0.31), 0.105, 0xefaf6a);
                m.ball(at(0., 0.77, -0.25), Vec3::splat(0.125), 0xffdfac);
            }
            "deputy-lead" => {
                m.item(
                    root * Mat4::from_translation(v(0., 0.41, -0.68))
                        * Mat4::from_scale(v(0.61, 0.43, 0.052)),
                    0x202939,
                    0.,
                    false,
                );
                m.item(
                    root * Mat4::from_translation(v(0., 0.41, -0.645))
                        * Mat4::from_scale(v(0.53, 0.36, 0.02)),
                    0x8ba8dc,
                    1.,
                    false,
                );
            }
            "backend-dev" | "gitops-engineer" => {
                m.ball(at(0., 0.67, 0.26), v(0.67, 0.53, 0.44), 0x324264);
                m.limb(at(0., 0.69, -0.23), at(0., 0.39, -0.29), 0.052, 0xfdf8eb);
            }
            "pixel-artist" | "ui-designer" => {
                m.ball(face(0., 0.49, 0.04), v(0.86, 0.23, 0.75), color);
                m.ball(face(0., 0.63, 0.04), Vec3::splat(0.11), 0xffdb92);
            }
            "secops-guard" | "pipeline-doctor" => {
                m.ball(face(0., 0.33, 0.), v(0.92, 0.46, 0.91), 0x334253);
                m.ball(face(0., 0.25, -0.39), v(0.68, 0.09, 0.42), color);
            }
            "release-scribe" | "web-researcher" | "cross-reviewer" => {
                for side in [-1., 1.] {
                    m.ball(
                        face(side * 0.17, -0.04, -0.464),
                        v(0.235, 0.17, 0.045),
                        0x354258,
                    );
                }
                m.limb(
                    face(-0.08, -0.04, -0.48),
                    face(0.08, -0.04, -0.48),
                    0.033,
                    0x354258,
                );
            }
            _ => {}
        }
    }
    for side in [-1., 1.] {
        let phase = step + if side < 0. { PI } else { 0. };
        let swing = phase.sin();
        if close {
            let eye_height = if t > 0. && (t * 1.6) % 6. > 5.84 {
                0.024
            } else {
                0.098
            };
            m.ball(
                face(side * 0.17, -0.043, -0.44),
                v(0.065, eye_height, 0.047),
                0x271d28,
            );
            m.ball(face(side * 0.47, 0.02, 0.), v(0.124, 0.21, 0.17), skin);
            if matches!(role, "game-mechanic" | "playtest-qa" | "world-builder") {
                m.ball(
                    face(side * 0.486, 0.04, 0.01),
                    v(0.145, 0.34, 0.32),
                    0x242638,
                );
                m.ball(face(side * 0.57, 0.04, 0.01), v(0.038, 0.19, 0.17), color);
            }
        }
        let hip = at(side * 0.176, 0., 0.);
        let foot = if walking {
            at(
                side * 0.17,
                -0.79 + 0.22 * phase.cos().max(0.),
                swing * 0.365,
            )
        } else {
            at(side * 0.2, -0.51, -0.43)
        };
        let knee = joint(hip, foot, root.transform_vector3(-Vec3::Z), 0.45);
        if small {
            m.limb(hip, foot, 0.246, 0x27334d);
        } else {
            if close {
                m.limb(hip, knee, 0.225, 0x27334d);
                m.ball(knee, Vec3::splat(0.225), 0x27334d);
                m.limb(knee, foot, 0.21, 0x27334d);
            } else {
                m.limb(hip, knee, 0.225, 0x27334d);
                m.limb(knee, foot, 0.21, 0x27334d);
            }
            m.ball(
                foot + root.transform_vector3(v(0., 0., -0.1)),
                v(0.272, 0.19, 0.41),
                0x262639,
            );
        }
        let shoulder = at(0.31 * side, 0.62, 0.);
        let hand = if walking {
            at(side * 0.4, 0.02, -swing * 0.37)
        } else if waiting && side > 0. {
            at(0.61, 1.50, 0.)
        } else if working && work == Work::Thinking && side > 0. {
            at(0.21, 0.77, -0.38)
        } else if working && work == Work::Testing {
            at(side * 0.34, 0.45, -0.57)
        } else {
            at(
                side * 0.27,
                0.34 + if working && work == Work::Editing {
                    (t * 15. + side).sin() * 0.07
                } else {
                    0.
                },
                -0.61,
            )
        };
        let elbow = joint(
            shoulder,
            hand,
            root.transform_vector3(v(side, -1., 0.3)),
            0.395,
        );
        if close {
            arm(m, shoulder, elbow, hand, 0.199, coat, skin);
        } else {
            if small {
                m.limb(shoulder, hand, 0.194, coat);
            } else {
                m.limb(shoulder, elbow, 0.199, coat);
                m.limb(elbow, hand, 0.169, coat);
            }
            m.ball(hand, Vec3::splat(0.18), skin);
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn equal_links() {
        use super::*;
        let middle = joint(Vec3::ZERO, -Vec3::Y * 0.6, Vec3::Z, 0.5);
        assert!((middle.length() - 0.5).abs() < 0.0001);
        assert!((middle.distance(-Vec3::Y * 0.6) - 0.5).abs() < 0.0001);
    }
}
