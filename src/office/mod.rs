mod camera;
mod character;
#[cfg(not(target_arch = "wasm32"))]
mod frame_cache;
mod furniture;
mod gpu;
mod interior;
mod labels;
mod mesh;
mod scene;
mod seating;
mod shadows;
mod world;

pub use crate::model::Work;
use crate::model::{Lighting, Settings, Status};
use camera::Camera;
use chrono::{Datelike, Local, Timelike};
use eframe::{
    egui::{self, Key, Rect, vec2},
    egui_glow, glow,
};
use labels::{Hit, Labels};
use std::{sync::Arc, time::Duration};
use world::ROOMS;

pub struct Activity {
    pub session: u64,
    pub parent: Option<u64>,
    pub name: String,
    pub status: Status,
    pub elapsed: f32,
    pub work: Work,
    pub task: String,
}
impl Activity {
    pub fn label(&self) -> &'static str {
        match (&self.status, self.work) {
            (Status::Running, Work::Thinking) => t!("Thinking", "Suy nghĩ"),
            (Status::Running, Work::Editing) => t!("Editing files", "Sửa tệp"),
            (Status::Running, Work::Testing) => t!("Running tests", "Chạy test"),
            (Status::Sleeping, _) => t!("Idle", "Rảnh"),
            _ => self.status.label(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub session: Option<u64>,
}
impl Target {
    fn matches(&self, other: &Target) -> bool {
        self.name == other.name && (self.session.is_none() || self.session == other.session)
    }
}
pub struct Pick {
    pub menu: bool,
    pub name: String,
    pub session: Option<u64>,
}

pub struct Office {
    renderer: Option<Arc<gpu::Renderer>>,
    camera: Camera,
    pub labels: bool,
    pub following: Option<Target>,
    pub auto_follow: bool,
    pub current_only: bool,
    pub selected: Option<Target>,
    pub card: Option<Rect>,
    scene: scene::Scene,
    overlays: Labels,
    tick: f64,
    traffic: f32,
}

impl Office {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let mut office = Self::unloaded();
        office.prepare(gl)?;
        Ok(office)
    }
    pub fn prepare(&mut self, gl: &glow::Context) -> Result<(), String> {
        if self.renderer.is_none() {
            self.renderer = Some(Arc::new(gpu::Renderer::new(gl)?));
        }
        Ok(())
    }
    pub fn unloaded() -> Self {
        Self {
            renderer: None,
            camera: Camera::default(),
            labels: true,
            following: None,
            auto_follow: false,
            current_only: false,
            selected: None,
            card: None,
            scene: scene::Scene::default(),
            overlays: Labels::default(),
            tick: 0.,
            traffic: 0.,
        }
    }
    pub fn destroy(&self, gl: &glow::Context) {
        if let Some(renderer) = &self.renderer {
            renderer.destroy(gl);
        }
    }
    pub fn reset(&mut self) {
        self.release();
        self.camera.reset()
    }
    fn release(&mut self) {
        self.following = None;
        self.auto_follow = false;
        self.selected = None;
        self.card = None;
    }
    pub fn step(&mut self, back: bool) {
        let count = ROOMS.len();
        let i = match self.camera.room_index {
            Some(n) if back => (n + count - 1) % count,
            Some(n) => (n + 1) % count,
            None if back => count - 1,
            None => 0,
        };
        self.release();
        self.camera.room(ROOMS[i]);
    }
    fn follow(&mut self, key: Target) {
        self.auto_follow = false;
        self.following = Some(key.clone());
        self.selected = Some(key);
    }
    fn place_card(&self, bounds: Rect) -> Option<Rect> {
        if cfg!(target_arch = "wasm32") {
            return None;
        }
        let key = self.selected.as_ref()?;
        let p = self
            .scene
            .people
            .iter()
            .find(|p| key.matches(&p.key) && p.visible && bounds.contains(p.body))?;
        let size = vec2(
            300_f32.min(bounds.width() - 12.),
            if p.key.session.is_some() { 172. } else { 110. },
        );
        if size.x < 202. || size.y > bounds.height() - 8. {
            return None;
        }
        let edge = p.height * 0.47 + 14.;
        let candidates = [
            p.body + vec2(edge, -size.y * 0.42),
            p.body - vec2(edge + size.x, size.y * 0.42),
            p.body + vec2(-size.x / 2., edge),
            p.body - vec2(size.x / 2., edge + size.y + 30.),
        ];
        let toolbar = Rect::from_min_size(bounds.right_top() - vec2(284., 0.), vec2(284., 62.));
        let mut best = None;
        let mut score = usize::MAX;
        for pos in candidates {
            let area = Rect::from_min_size(pos.clamp(bounds.min, bounds.max - size), size);
            let cost = usize::from(area.intersects(toolbar)) * 1000
                + usize::from(area.expand(edge * 0.8).contains(p.body)) * 100
                + self
                    .scene
                    .people
                    .iter()
                    .filter(|q| q.visible && area.expand(10.).contains(q.body))
                    .count();
            if cost < score {
                score = cost;
                best = Some(area)
            }
        }
        best
    }

    pub fn view(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Settings,
        active: &[Activity],
        bottom_inset: f32,
    ) -> Option<Pick> {
        let (rect, response) = ui.allocate_exact_size(
            ui.available_size().max(vec2(2., 2.)),
            egui::Sense::click_and_drag(),
        );
        let renderer = self.renderer.clone()?;
        let (focused, time) = ui.input(|i| (i.focused, i.time));
        self.card = None;
        if !ui.is_rect_visible(rect) || ui.input(|i| i.viewport().minimized == Some(true)) {
            return None;
        }
        let mut bounds = rect.shrink(7.);
        bounds.max.y -= bottom_inset.min(bounds.height().max(0.) * 0.6);
        if !bounds.is_positive() {
            return None;
        }
        let now = Local::now();
        let hour = now.hour() as f32 + now.minute() as f32 / 60.;
        let declination =
            0.409 * ((now.ordinal() as f32 - 81.) * std::f32::consts::TAU / 365.).sin();
        let latitude = 21.03_f32.to_radians();
        let angle = (hour - 12.) * std::f32::consts::PI / 12.;
        let altitude =
            latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * angle.cos();
        let day = match cfg.lighting {
            Lighting::Day => 1.,
            Lighting::Night => 0.,
            Lighting::Auto => ((altitude + 0.12) * 4.).clamp(0., 1.),
        };
        if focused && cfg.lighting != Lighting::Night {
            ui.ctx()
                .request_repaint_after(Duration::from_secs(60 - u64::from(now.second())));
        }
        let animate =
            focused && !cfg.reduced_motion && active.iter().any(|a| a.status == Status::Running);
        let tracked = self.following.as_ref().is_some_and(|key| {
            active.iter().any(|a| {
                a.status == Status::Running
                    && a.name == key.name
                    && key.session.is_none_or(|id| a.session == id)
            })
        });
        let interval = if tracked { 0.1 } else { 0.32 };
        if animate {
            let delta = time - self.tick;
            if delta >= interval || self.tick == 0. {
                self.tick = time;
                if self.following.is_none() {
                    self.traffic += delta.min(interval) as f32;
                }
            }
            ui.ctx().request_repaint_after(Duration::from_secs_f64(
                (self.tick + interval - time).max(0.),
            ));
        }
        let clock = if animate { self.tick as f32 } else { 0. };
        if !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Space))
            && let Some(target) = self.selected.clone().or_else(|| {
                active
                    .iter()
                    .find(|a| Some(a.session) == cfg.current)
                    .map(|a| Target {
                        name: a.name.clone(),
                        session: Some(a.session),
                    })
            })
        {
            self.follow(target);
        }
        self.scene
            .assemble(cfg, active, clock, self.following.as_ref());
        if let Some(target) = &self.following {
            if let Some(point) = self.scene.locate(target) {
                self.camera.follow(point)
            } else {
                self.following = None;
            }
        }
        let (view, manual) = self
            .camera
            .navigate(&response, cfg.reduced_motion, bottom_inset);
        if manual {
            self.release();
        }
        self.scene.project(view, rect);
        let moving = self.camera.moving() || response.dragged();
        if self.camera.moving() && focused {
            ui.ctx().request_repaint_after(Duration::from_millis(24));
        }
        let mesh = Arc::clone(&self.scene.mesh);
        let frame = gpu::Frame {
            camera: view,
            revision: self.scene.revision,
            day,
            angle,
            time: self.traffic,
        };
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                renderer.paint(info, painter, &mesh, frame, moving);
            })),
        });
        self.card = self.place_card(bounds);
        let hit = self.overlays.draw(
            ui,
            labels::Layout {
                people: &self.scene.people,
                groups: &self.scene.seating.groups,
                jobs: active,
                cfg,
                view,
                rect,
                bounds,
                cursor: response.hover_pos().filter(|_| response.hovered()),
                enabled: self.labels,
                selected: self.selected.as_ref(),
                card: self.card,
            },
        );
        if !response.clicked() && !response.secondary_clicked() {
            return None;
        }
        ui.ctx().request_repaint();
        match hit {
            Some(Hit::Agent(i)) => {
                let key = self.scene.people[i].key.clone();
                let menu = response.secondary_clicked();
                self.auto_follow = false;
                if menu {
                    self.selected = None;
                } else if response.double_clicked() {
                    self.follow(key.clone());
                } else {
                    self.following = None;
                    self.selected = Some(key.clone());
                }
                self.card = self.place_card(bounds);
                Some(Pick {
                    menu,
                    name: key.name,
                    session: key.session,
                })
            }
            Some(Hit::Page(room, page)) if response.clicked() => {
                self.release();
                self.scene.seating.groups[room].page = page;
                None
            }
            Some(Hit::Room(i)) if response.clicked() => {
                self.release();
                self.camera.room(ROOMS[i]);
                None
            }
            _ => {
                self.selected = None;
                self.card = None;
                if response.double_clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    self.release();
                    if let Some(room) = camera::floor_room(view, rect, pos) {
                        self.camera.room(room);
                    } else {
                        self.camera.reset()
                    }
                }
                None
            }
        }
    }
}
