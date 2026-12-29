//! One native colour buffer for the 3D rectangle only. egui still paints its
//! widgets on every input event. During a camera drag we render directly.
use super::gpu::Frame;
use eframe::{
    egui::PaintCallbackInfo,
    egui_glow::Painter,
    glow::{self, HasContext},
};

#[derive(Default)]
pub struct Cache {
    storage: Option<(glow::Framebuffer, glow::Renderbuffer)>,
    size: [i32; 2],
    frame: Option<Frame>,
}
impl Cache {
    pub fn paint(
        &mut self,
        info: PaintCallbackInfo,
        painter: &Painter,
        frame: Frame,
        moving: bool,
        draw: impl FnOnce(),
    ) {
        let gl = painter.gl();
        let viewport = info.viewport_in_pixels();
        let [w, h] = [viewport.width_px, viewport.height_px];
        let [x, y] = [viewport.left_px, viewport.from_bottom_px];
        // Cap the single RGBA8 surface at 8 MiB. A multisampled destination
        // cannot reliably accept a single-sample blit on all GL drivers.
        if moving
            || w <= 0
            || h <= 0
            || w.saturating_mul(h) > 2_097_152
            || !info.clip_rect.contains_rect(info.viewport)
        {
            self.frame = None;
            draw();
            return;
        }
        unsafe {
            if self.storage.is_none() {
                if gl.get_parameter_i32(glow::SAMPLES) > 0 {
                    draw();
                    return;
                }
                let Ok(fbo) = gl.create_framebuffer() else {
                    draw();
                    return;
                };
                let Ok(rgb) = gl.create_renderbuffer() else {
                    gl.delete_framebuffer(fbo);
                    draw();
                    return;
                };
                self.storage = Some((fbo, rgb));
            }
            let (fbo, rgb) = self.storage.unwrap();
            let target = painter.intermediate_fbo();
            if self.size == [w, h] && self.frame == Some(frame) {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
                gl.blit_framebuffer(
                    0,
                    0,
                    w,
                    h,
                    x,
                    y,
                    x + w,
                    y + h,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, target);
                return;
            }
            draw();
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo));
            if self.size != [w, h] {
                self.frame = None;
                self.size = [0, 0];
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rgb));
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, w, h);
                gl.bind_renderbuffer(glow::RENDERBUFFER, None);
                gl.framebuffer_renderbuffer(
                    glow::DRAW_FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(rgb),
                );
                if gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE
                {
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
                    return;
                }
                self.size = [w, h];
            }
            // egui's scissor is relative to the window. Here the destination
            // starts at zero, so use the whole temporary colour attachment.
            gl.disable(glow::SCISSOR_TEST);
            gl.blit_framebuffer(
                x,
                y,
                x + w,
                y + h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.enable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
            self.frame = Some(frame);
        }
    }
    pub fn destroy(&mut self, gl: &glow::Context) {
        if let Some((fbo, rgb)) = self.storage.take() {
            unsafe {
                gl.delete_renderbuffer(rgb);
                gl.delete_framebuffer(fbo);
            }
        }
    }
}
