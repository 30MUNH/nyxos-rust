use super::mesh::{Instance, Mesh};
use crate::model::Settings;
use glam::{Mat4, Vec3, vec3 as v};
use std::sync::LazyLock;

#[derive(Clone, Copy)]
pub struct Room {
    pub center: Vec3,
    pub width: f32,
    pub depth: f32,
    pub index: Option<usize>,
    pub label: [&'static str; 2],
}
impl Room {
    pub fn contains(self, p: Vec3) -> bool {
        let d = (p - self.center).abs();
        d.x <= self.width / 2. && d.z <= self.depth / 2.
    }
    pub fn sign(self) -> Vec3 {
        let height = match self.index {
            Some(0) => 4.8,
            None if self.center.z > 11. => 3.25,
            _ if self.center.z > 11. => 1.12,
            _ => 4.,
        };
        v(
            self.center.x,
            height,
            if self.center.z < 11. { 0.09 } else { 24.13 },
        )
    }
    pub fn title(self, cfg: &Settings) -> String {
        let label = self.label[usize::from(crate::lang::vi())];
        let Some(i) = self.index else {
            return label.into();
        };
        let name = &cfg.rooms[i];
        if name != &name.to_uppercase() {
            return name.clone();
        }
        if self.label.iter().any(|l| name == &l.to_uppercase()) {
            return label.to_owned();
        }
        name.clone()
    }
}
const fn room(
    x: f32,
    z: f32,
    width: f32,
    depth: f32,
    index: Option<usize>,
    label: [&'static str; 2],
) -> Room {
    Room {
        center: v(x, 0., z),
        width,
        depth,
        index,
        label,
    }
}
pub const ROOMS: [Room; 10] = [
    room(8., 5., 16., 10., Some(0), ["Management", "Điều hành"]),
    room(
        21.5,
        5.,
        11.,
        10.,
        Some(6),
        ["UI UX Design", "Thiết kế UI UX"],
    ),
    room(33.5, 5., 13., 10., None, ["Servers", "Máy chủ"]),
    room(4.5, 18.5, 9., 11., None, ["Lobby", "Sảnh khách"]),
    room(
        15.5,
        18.5,
        13.,
        11.,
        Some(1),
        ["DevOps & Security", "DevOps & Bảo mật"],
    ),
    room(
        27.,
        18.5,
        10.,
        11.,
        Some(2),
        ["Releases & Reports", "Phát hành & Báo cáo"],
    ),
    room(37., 18.5, 10., 11., Some(3), ["Game 3D", "Game 3D"]),
    room(45., 5., 10., 10., Some(4), ["QA & Review", "QA & Review"]),
    room(47., 18.5, 10., 11., Some(5), ["Research", "Nghiên cứu"]),
    room(
        55.,
        5.,
        10.,
        10.,
        Some(7),
        ["Backend Development", "Phát triển Backend"],
    ),
];

#[derive(serde::Deserialize)]
pub struct Seat {
    pub name: String,
    pub room: usize,
    pub slot: usize,
    pub color: u32,
    pub route: Vec<[f32; 2]>,
    pub south: bool,
}
pub const DESKS: usize = 4;

pub static SEATS: LazyLock<Vec<Seat>> = LazyLock::new(|| {
    let mut seats: Vec<Seat> =
        serde_json::from_str(include_str!("../../assets/seats.json")).unwrap();
    // The imported plan numbers the two executive desks independently from zero.
    seats
        .iter_mut()
        .find(|s| s.name == "deputy-lead")
        .unwrap()
        .slot = 1;
    for room in 0..crate::model::ROOMS.len() {
        for slot in 0..DESKS {
            if !seats.iter().any(|s| s.room == room && s.slot == slot) {
                let first = seats
                    .iter()
                    .find(|s| s.room == room && s.slot == 0)
                    .unwrap();
                seats.push(first.extra(slot));
            }
        }
    }
    seats
});

pub fn position(p: [f32; 2]) -> Vec3 {
    v(p[0], 0., p[1])
}

impl Seat {
    pub fn position(&self) -> Vec3 {
        position(*self.route.last().unwrap())
    }

    // Follow the original route to the door, then use the aisle behind the
    // chosen row. The studio door is offset and the operations room is wider.
    fn extra(&self, slot: usize) -> Seat {
        let right = slot % 2 == 1;
        let route = if self.room == 0 {
            let x = if right { 12.6 } else { 3.8 };
            vec![[8., 2.6], [10.45, 2.6], [10.45, 6.75], [x, 6.75], [x, 7.65]]
        } else {
            let mut route = self.route[..self.route.len() - 3].to_vec();
            let door = route.last().unwrap()[0];
            let left = self.position().x;
            let x = if right { 2. * door - left } else { left };
            let (aisle, z) = if slot < 2 {
                (self.route[self.route.len() - 2][1], self.position().z)
            } else if self.south {
                // Clear the QA display table and its monitors along the back wall.
                (2.15, 2.94)
            } else {
                (22.5, 21.01)
            };
            route.extend([[door, aisle], [x, aisle], [x, z]]);
            route
        };
        Seat {
            name: String::new(),
            room: self.room,
            slot,
            color: 0x9e85ff,
            route,
            south: self.south,
        }
    }
}

pub fn workstation(room: usize, slot: usize) -> &'static Seat {
    SEATS
        .iter()
        .find(|s| s.room == room && s.slot == slot)
        .unwrap()
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Part {
    matrix: [f32; 16],
    night: u32,
    day: u32,
    shape: u8,
    glow: u8,
    monitor: u8,
    pad: u8,
}
fn rgba(c: u32, glow: u8) -> [f32; 4] {
    [
        ((c >> 16) & 255) as f32 / 255.,
        ((c >> 8) & 255) as f32 / 255.,
        (c & 255) as f32 / 255.,
        glow as f32,
    ]
}
// Geometry from the original desk plan, stored as 76-byte little-endian instance records.
// Only cars and avatars need a new transform each frame.
pub(super) fn parts() -> impl Iterator<Item = (usize, Instance, bool)> {
    let mut window = 0;
    include_bytes!("../../assets/office.bin")
        .chunks_exact(size_of::<Part>())
        .filter_map(move |bytes| {
            let mut p: Part = bytemuck::pod_read_unaligned(bytes);
            let [x, y, z] = [p.matrix[12], p.matrix[13], p.matrix[14]];
            // The labels are screen-space now. Drop the old empty hoardings and posts.
            if p.shape == 0
                && p.night == 0x22262c
                && y > 1.
                && (z.abs() < 0.26 || (z - 24.).abs() < 0.2 || (z - 13.12).abs() < 0.01)
            {
                return None;
            }
            if p.glow == 1 && matches!(p.night, 0x263043 | 0xffd88a) {
                window += 1;
                if window % 4 != 0 {
                    return None;
                }
                (p.night, p.day) = if p.night == 0xffd88a {
                    (0x907661, 0x9aaebf)
                } else {
                    (0x30394e, 0x849bac)
                };
            }
            if (0.29..0.31).contains(&y) && p.matrix[0] > 6. {
                (p.night, p.day) = match p.night {
                    0x867d99 => (0x88624d, 0xcfa780),
                    0x7b7f9c => (0x766c8d, 0xd7cce3),
                    0x747c8a => (0x4f6072, 0x9baabe),
                    0x838487 => (0xada292, 0xe5ddce),
                    0x748398 => (0x526a80, 0xb1c6db),
                    0x738b7b => (0x526f62, 0xabc9b4),
                    0x73868c => (0x567880, 0xabcfd1),
                    0x8c8468 => (0x907353, 0xdec8a4),
                    0x8f747d => (0x735f69, 0xd5bcc4),
                    _ => (p.night, p.day),
                };
            }
            if p.monitor != 0 && (9.0..22.).contains(&x) && z > 13. {
                (p.night, p.day) = (0x358dad, 0x326483);
            }
            let mut mat = Mat4::from_cols_array(&p.matrix);
            if p.shape == 1 {
                mat *= Mat4::from_scale(Vec3::splat(2.))
            }
            let beanbag = p.shape == 1 && p.night == 0x9d7b65;
            Some((
                p.shape as usize,
                Instance {
                    matrix: mat.to_cols_array(),
                    color: rgba(p.night, p.glow),
                    daylight: rgba(p.day, p.glow),
                },
                beanbag,
            ))
        })
}

pub fn batches() -> [Vec<Instance>; 6] {
    let mut groups: [Vec<Instance>; 6] = Default::default();
    for (shape, instance, beanbag) in parts() {
        if !beanbag {
            groups[shape].push(instance);
        }
    }
    let props = super::interior::furnish();
    groups[0].extend(props.boxes);
    groups[1].extend(props.round);
    groups
}

pub fn active_screen(m: &mut Mesh, seat: Vec3, south: bool, color: u32, t: f32) {
    let direction = if south { 1. } else { -1. };
    let dual = seat.x == 8. || (!south && (9.0..22.).contains(&seat.x));
    let distance = if seat.x == 8. {
        1.15
    } else if south {
        0.95
    } else {
        0.92
    };
    let center = seat + v(0., 1.59, direction * distance);
    for &dx in if dual { &[-0.62, 0.62][..] } else { &[0.][..] } {
        let p = center + Vec3::X * dx;
        m.light(p, v(0.82, 0.45, 0.015), 0x202e46);
        for i in 0..5 {
            let width = 0.21 + 0.31 * (t * 2. + i as f32 * 13.).sin().abs();
            m.light(
                p + v(
                    (width - 0.65) * 0.5,
                    0.15 - i as f32 * 0.07,
                    -direction * 0.012,
                ),
                v(width, 0.026, 0.012),
                if i % 2 == 0 { color } else { 0x94dab6 },
            );
        }
    }
}
