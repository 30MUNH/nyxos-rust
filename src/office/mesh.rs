use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Instance {
    pub matrix: [f32; 16],
    pub color: [f32; 4],
    pub daylight: [f32; 4],
}
#[derive(Clone, Default)]
pub struct Mesh {
    pub boxes: Vec<Instance>,
    pub round: Vec<Instance>,
    pub fine: Vec<Instance>,
}
impl Mesh {
    pub fn item(&mut self, matrix: Mat4, c: u32, lit: f32, round: bool) {
        let rgba = [
            ((c >> 16) & 255) as f32 / 255.,
            ((c >> 8) & 255) as f32 / 255.,
            (c & 255) as f32 / 255.,
            lit,
        ];
        let item = Instance {
            matrix: matrix.to_cols_array(),
            color: rgba,
            daylight: rgba,
        };
        if round {
            self.round.push(item)
        } else {
            self.boxes.push(item)
        }
    }
    pub fn block(&mut self, p: Vec3, size: Vec3, c: u32) {
        self.item(
            Mat4::from_translation(p) * Mat4::from_scale(size),
            c,
            0.,
            false,
        )
    }
    pub fn light(&mut self, p: Vec3, size: Vec3, c: u32) {
        self.item(
            Mat4::from_translation(p) * Mat4::from_scale(size),
            c,
            1.,
            false,
        )
    }
    pub fn ball(&mut self, p: Vec3, size: Vec3, c: u32) {
        self.item(
            Mat4::from_translation(p) * Mat4::from_scale(size),
            c,
            0.,
            true,
        )
    }
    pub fn limb(&mut self, a: Vec3, b: Vec3, r: f32, c: u32) {
        let d = b - a;
        if d.length_squared() < 0.000001 {
            return;
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize());
        self.item(
            Mat4::from_scale_rotation_translation(
                Vec3::new(r, d.length() + r * 0.55, r),
                rotation,
                (a + b) * 0.5,
            ),
            c,
            0.,
            true,
        );
    }
}
pub fn vertices(shape: usize) -> Vec<[f32; 6]> {
    let mut vertices = Vec::new();
    let mut point = |v: Vec3, n: Vec3| vertices.push([v.x, v.y, v.z, n.x, n.y, n.z]);
    if shape == 2 || shape == 3 {
        let segments = if shape == 2 { 7 } else { 8 };
        let point_at = |i: i32| {
            let a = std::f32::consts::TAU * i as f32 / segments as f32;
            Vec3::new(a.sin(), 0., a.cos())
        };
        let y = Vec3::Y * 0.5;
        for i in 0..segments {
            let a = point_at(i);
            let b = point_at(i + 1);
            let top = if shape == 2 { y } else { y + a };
            let normal = (b - a).cross(top - a + y).normalize();
            for v in [a - y, b - y, top] {
                point(v, normal)
            }
            for v in [a - y, -y, b - y] {
                point(v, -Vec3::Y)
            }
            if shape == 3 {
                for v in [a + y, b - y, b + y] {
                    point(v, normal)
                }
                for v in [a + y, b + y, y] {
                    point(v, Vec3::Y)
                }
            }
        }
    } else if shape == 1 || shape == 6 {
        // Small static details and distant avatars use the same coarse sphere.
        let (rings, slices) = if shape == 1 { (5, 7) } else { (7, 10) };
        let sample = |i: i32, j: i32| {
            let theta = std::f32::consts::TAU * i as f32 / slices as f32;
            let phi = std::f32::consts::PI * (j as f32 / rings as f32 - 0.5);
            Vec3::new(theta.cos() * phi.cos(), phi.sin(), theta.sin() * phi.cos())
        };
        for i in 0..slices {
            for j in 0..rings {
                let a = sample(i, j);
                let b = sample(i + 1, j);
                let c = sample(i + 1, j + 1);
                let d = sample(i, j + 1);
                if j > 0 {
                    for v in [a, b, c] {
                        point(v * 0.5, v)
                    }
                }
                if j + 1 < rings {
                    for v in [c, d, a] {
                        point(v * 0.5, v)
                    }
                }
            }
        }
    } else {
        for n in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
            let u = Vec3::new(n.y, n.z, n.x);
            let v = n.cross(u);
            for (x, y) in [
                (-1., -1.),
                (1., -1.),
                (1., 1.),
                (1., 1.),
                (-1., 1.),
                (-1., -1.),
            ] {
                point((n + u * x + v * y) * 0.5, n)
            }
        }
    }
    vertices
}
