use crate::{
    model::{Lighting, Settings},
    office::Office,
    theme,
};
use eframe::egui;
use wasm_bindgen::prelude::*;
struct WebOffice {
    office: Office,
    settings: Settings,
}
impl eframe::App for WebOffice {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("NyxOS");
                if ui.button(t!("Overview", "Toàn cảnh")).clicked() {
                    self.office.reset()
                }
                ui.toggle_value(&mut self.office.labels, t!("Room names", "Tên phòng"));
                ui.selectable_value(
                    &mut self.settings.lighting,
                    Lighting::Auto,
                    t!("Real time", "Giờ thật"),
                );
                ui.selectable_value(
                    &mut self.settings.lighting,
                    Lighting::Day,
                    t!("Day", "Ngày"),
                );
                ui.selectable_value(
                    &mut self.settings.lighting,
                    Lighting::Night,
                    t!("Night", "Đêm"),
                );
                ui.label(t!("WebGL 2 · Office viewer", "WebGL 2 · Xem văn phòng"));
            });
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                self.office.view(ui, &self.settings, &[], 0.);
            });
    }
}
#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    let canvas = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .get_element_by_id("office")
        .unwrap()
        .dyn_into()?;
    let options = eframe::WebOptions {
        depth_buffer: 24,
        ..Default::default()
    };
    eframe::WebRunner::new()
        .start(
            canvas,
            options,
            Box::new(|cc| {
                theme::apply(&cc.egui_ctx);
                Ok(Box::new(WebOffice {
                    office: Office::new(cc.gl.as_deref().ok_or("WebGL 2")?)?,
                    settings: Settings::default(),
                }))
            }),
        )
        .await
}
