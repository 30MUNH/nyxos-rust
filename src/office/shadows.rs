use super::mesh::Instance;
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec2, Vec3Swizzles, vec2};

// Project a soft footprint onto the floor for each static object, once per GL context.
// World units [-34,94] x [-20,44] cover the building, its pavements and nearby street.
const WIDTH: i32 = 1536;
const HEIGHT: i32 = 768;
const SCALE: f32 = 12.;
fn footprint(pixels: &mut [u8], center: Vec2, half_size: Vec2, opacity: f32) {
    let center = (center + vec2(34., 20.)) * SCALE;
    let size = half_size * SCALE;
    let blur = 4.5;
    let extent = size + Vec2::splat(blur);
    let start = (center - extent).floor().as_ivec2();
    let end = (center + extent).ceil().as_ivec2();
    for y in start.y.max(0)..end.y.min(HEIGHT) {
        for x in start.x.max(0)..end.x.min(WIDTH) {
            let delta = (vec2(x as f32 + 0.5, y as f32 + 0.5) - center).abs() - size;
            let distance = delta.max(Vec2::ZERO).length();
            let strength = opacity * (1. - distance / blur).max(0.).powi(2);
            let value = &mut pixels[(y * WIDTH + x) as usize];
            *value = (*value).max((strength * 255.) as u8);
        }
    }
}
pub fn bake(gl: &glow::Context, groups: &[Vec<Instance>]) -> Result<glow::Texture, String> {
    let mut pixels = vec![0; (WIDTH * HEIGHT) as usize];
    for (shape, instances) in groups.iter().take(4).enumerate() {
        for instance in instances {
            let m = Mat4::from_cols_array(&instance.matrix);
            let p = m.w_axis.truncate();
            if instance.color[3] > 0. || p.y < 0.36 {
                continue;
            }
            let axes = m.x_axis.abs() + m.z_axis.abs();
            let size = vec2(axes.x, axes.z) * if shape >= 2 { 0.78 } else { 0.48 };
            let h = m.y_axis.y.abs();
            if h < 0.035 || p.y - h * 0.5 > 4. {
                continue;
            }
            let offset = vec2(-0.21, 0.14) * p.y.min(4.);
            footprint(
                &mut pixels,
                p.xz() + offset,
                size,
                if p.y > 1.5 { 0.18 } else { 0.32 },
            );
        }
    }
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        for prop in [glow::TEXTURE_MAG_FILTER, glow::TEXTURE_MIN_FILTER] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, prop, glow::LINEAR as i32);
        }
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::R8 as i32,
            WIDTH,
            HEIGHT,
            0,
            glow::RED,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        Ok(texture)
    }
}
