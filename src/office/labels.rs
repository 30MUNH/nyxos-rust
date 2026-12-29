use super::{Activity, Target, camera::screen, character::Detail, scene::Person, world::ROOMS};
use crate::{
    model::{Settings, Status},
    theme::*,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, vec2};
use glam::Mat4;
use std::time::Duration;

#[derive(Default)]
pub struct Labels {
    hovered: Option<(Target, Rect)>,
    occupied: Vec<Rect>,
    order: Vec<usize>,
}
pub enum Hit {
    Agent(usize),
    Room(usize),
    Page(usize, usize),
}

pub struct Layout<'a> {
    pub people: &'a [Person],
    pub groups: &'a [super::seating::Groups],
    pub jobs: &'a [Activity],
    pub cfg: &'a Settings,
    pub view: Mat4,
    pub rect: Rect,
    pub bounds: Rect,
    pub cursor: Option<Pos2>,
    pub enabled: bool,
    pub selected: Option<&'a Target>,
    pub card: Option<Rect>,
}

fn priority(job: Option<&Activity>) -> u8 {
    match job.map(|a| &a.status) {
        Some(Status::Waiting | Status::Failed | Status::Blocked | Status::Feedback) => 0,
        Some(Status::Running | Status::Queued) => 1,
        Some(Status::Done) => 2,
        _ => 3,
    }
}

fn tint(status: Option<&Status>) -> Color32 {
    match status {
        Some(Status::Waiting | Status::Blocked | Status::Feedback | Status::Queued) => GOLD,
        Some(Status::Failed) => RED,
        Some(Status::Running) => ACCENT,
        Some(Status::Done) => GREEN,
        _ => MUTED,
    }
}

fn glyph(painter: &egui::Painter, center: Pos2, status: Option<&Status>) {
    let ink = tint(status);
    let stroke = Stroke::new(1.65f32, ink);
    let line = |a, b| painter.line_segment([center + a, center + b], stroke);
    match status {
        Some(Status::Blocked | Status::Queued) => {
            painter.circle_stroke(center, 4.7, Stroke::new(1.3f32, ink));
            line(vec2(0., -3.), vec2(0., 0.));
            line(vec2(0., 0.), vec2(2.5, 1.));
        }
        Some(Status::Done) => {
            line(vec2(-4., 0.), vec2(-1., 3.));
            line(vec2(-1., 3.), vec2(4., -3.));
        }
        Some(Status::Failed | Status::Waiting | Status::Feedback) => {
            line(vec2(0., -5.), vec2(0., 1.));
            painter.circle_filled(center + vec2(0., 4.), 1.1, ink);
        }
        Some(Status::Running) => {
            for (x, y) in [(-4., 1.8), (0., 4.), (4., 2.7)] {
                line(vec2(x, -y), vec2(x, y));
            }
        }
        _ => {
            painter.circle_stroke(center, 3.4, stroke);
        }
    }
}

fn place(bounds: Rect, occupied: &mut Vec<Rect>, rect: Rect, direction: f32) -> Option<Rect> {
    if rect.width() > bounds.width() {
        return None;
    }
    let dx = rect
        .left()
        .clamp(bounds.left(), bounds.right() - rect.width())
        - rect.left();
    for row in 0..4 {
        for side in [0., -1., 1.] {
            let shift = vec2(
                dx + side * (rect.width() * 0.48 + 4.),
                row as f32 * (rect.height() + 3.) * direction,
            );
            let candidate = rect.translate(shift);
            if bounds.contains_rect(candidate) && !occupied.iter().any(|r| r.intersects(candidate))
            {
                occupied.push(candidate.expand(2.));
                return Some(candidate);
            }
        }
    }
    None
}

impl Labels {
    pub fn draw(&mut self, ui: &egui::Ui, layout: Layout<'_>) -> Option<Hit> {
        let Layout {
            people,
            groups,
            jobs,
            cfg,
            view,
            rect,
            bounds,
            cursor,
            enabled,
            selected,
            card,
        } = layout;
        let painter = ui.painter().with_clip_rect(bounds);
        self.occupied.clear();
        self.occupied.extend(card);
        self.occupied.push(Rect::from_min_size(
            rect.right_top() - vec2(284., 0.),
            vec2(284., 62.),
        ));
        self.order.clear();
        let mut hover = None;
        let mut distance = f32::INFINITY;
        for (i, p) in people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.visible && bounds.contains(p.body))
        {
            self.order.push(i);
            let hit =
                Rect::from_center_size(p.body, vec2((p.height * 0.64).max(22.), p.height.max(22.)));
            self.occupied.push(hit.shrink(2.));
            if let Some(point) = cursor
                && hit.contains(point)
                && point.distance(p.body) < distance
            {
                hover = Some(i);
                distance = point.distance(p.body);
            }
            if let Some(a) = p.job.map(|j| &jobs[j])
                && a.status == Status::Running
                && a.elapsed < 1.6
                && !cfg.reduced_motion
                && let Some(parent) = a.parent
                && let Some(source) = people
                    .iter()
                    .find(|q| q.key.session == Some(parent) && q.visible && bounds.contains(q.body))
            {
                painter.line_segment(
                    [source.head, p.head],
                    Stroke::new(1.25f32, ACCENT.gamma_multiply(0.72)),
                );
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f32(1.61 - a.elapsed));
            }
        }
        if hover.is_none()
            && let Some((key, area)) = &self.hovered
            && cursor.is_some_and(|pt| area.contains(pt))
        {
            hover = people.iter().position(|p| &p.key == key);
        }
        self.hovered = None;
        let chosen = |p: &Person| {
            selected.is_some_and(|s| s.matches(&p.key))
                || (p.key.session.is_some() && p.key.session == cfg.current)
        };
        self.order.sort_by_key(|&i| {
            let p = &people[i];
            (
                hover != Some(i),
                priority(p.job.map(|j| &jobs[j])),
                !chosen(p),
            )
        });
        let mut hit = hover.map(Hit::Agent);
        for &i in &self.order {
            let p = &people[i];
            let job = p.job.map(|j| &jobs[j]);
            let status = job.map(|a| &a.status);
            let rank = priority(job);
            let over = hover == Some(i);
            // Keep a single identity next to an open inspector. In a close-up
            // a screen-space ring would cross the monitor and hands.
            let inspecting = card.is_some() && selected.is_some_and(|key| key.matches(&p.key));
            let selected = chosen(p);
            if (over || selected) && p.detail != Detail::Close {
                let center = p.body + vec2(0., p.height * 0.55);
                painter.add(egui::epaint::EllipseShape::stroke(
                    center,
                    vec2(p.height * 0.48 + 4., p.height * 0.19 + 2.),
                    Stroke::new(1.5f32, ACCENT),
                ));
            }
            if inspecting && p.detail == Detail::Close {
                continue;
            }
            let full = over || (enabled && (selected || rank == 0 || p.detail != Detail::Overview));
            if !full && (!enabled || rank == 3) {
                continue;
            }
            let mut text = String::new();
            if full {
                text = p.key.name.clone();
                if let Some(a) = job
                    && rank != 3
                {
                    text.push_str(" · ");
                    text.push_str(a.label());
                    if a.status == Status::Running && p.detail != Detail::Overview {
                        text.push_str(&format!(" {}s", a.elapsed as u64));
                    }
                }
            }
            let font = bold(12.);
            let galley = painter.layout_no_wrap(text, font, TEXT);
            let task = job
                .filter(|a| full && p.detail != Detail::Overview && rank < 2 && !a.task.is_empty());
            let sub = task.map(|a| {
                painter.layout_no_wrap(a.task.clone(), FontId::proportional(11.5), SECONDARY)
            });
            let width = if full {
                (galley.size().x + 30.).max(sub.as_ref().map_or(0., |g| g.size().x + 18.))
            } else {
                18.
            };
            let height = if sub.is_some() {
                41.
            } else if full {
                23.
            } else {
                18.
            };
            let anchor = p.head - vec2(0., (11. - p.height * 0.5).max(0.) + 4.);
            let base = Rect::from_center_size(anchor - vec2(0., height / 2.), vec2(width, height));
            let Some(area) = place(bounds, &mut self.occupied, base, -1.).or_else(|| {
                if !full {
                    return None;
                }
                place(
                    bounds,
                    &mut self.occupied,
                    Rect::from_center_size(anchor - vec2(0., 9.), vec2(18., 18.)),
                    -1.,
                )
            }) else {
                continue;
            };
            let tag = area.width() > 18.;
            let hot = over || cursor.is_some_and(|pt| area.contains(pt)) && hit.is_none();
            if hot {
                hit = Some(Hit::Agent(i));
                self.hovered = Some((
                    p.key.clone(),
                    area.union(Rect::from_center_size(p.head, vec2(12., 10.))),
                ));
            }
            if area.center_bottom().distance(p.head) > 9. {
                painter.line_segment(
                    [area.center_bottom(), p.head],
                    Stroke::new(1f32, tint(status).gamma_multiply(0.68)),
                );
            }
            let edge = if hot {
                ACCENT
            } else if rank == 0 {
                tint(status)
            } else {
                LINE
            };
            painter.rect(
                area,
                if tag { 7. } else { 9. },
                if hot { SELECTED } else { PANEL },
                Stroke::new(1f32, edge),
                StrokeKind::Inside,
            );
            glyph(
                &painter,
                if tag {
                    area.min + vec2(12., 11.5)
                } else {
                    area.center()
                },
                status,
            );
            if tag {
                painter.galley(
                    area.min + vec2(22., (23. - galley.size().y) * 0.5),
                    galley,
                    TEXT,
                );
                if let Some(g) = sub {
                    painter.galley(area.min + vec2(9., 21.), g, SECONDARY);
                }
            }
        }
        for (i, room) in ROOMS.iter().enumerate() {
            let pages = room.index.filter(|&n| groups[n].count > 1);
            if !enabled && pages.is_none() {
                continue;
            }
            let pos = screen(view, rect, room.sign());
            if !bounds.contains(pos) {
                continue;
            }
            let front = room.center.z > 11.;
            let sign = room.title(cfg);
            let font = FontId::proportional(12.);
            let size = painter
                .layout_no_wrap(sign.clone(), font.clone(), TEXT)
                .size();
            let direction = if front { 1. } else { -1. };
            let extra = if pages.is_some() { 90. } else { 0. };
            let base = Rect::from_center_size(
                pos + vec2(0., direction * 16.),
                vec2(
                    size.x + 16. + extra,
                    if pages.is_some() { 27. } else { 21. },
                ),
            );
            let Some(area) = place(bounds, &mut self.occupied, base, direction) else {
                continue;
            };
            let mut title = area;
            title.max.x -= extra;
            let over = hit.is_none() && cursor.is_some_and(|pt| title.contains(pt));
            if over {
                hit = Some(Hit::Room(i))
            }
            painter.rect_filled(
                area,
                6.,
                if over {
                    SELECTED
                } else {
                    Color32::from_rgba_unmultiplied(24, 26, 35, 225)
                },
            );
            painter.text(
                title.center(),
                Align2::CENTER_CENTER,
                sign,
                font,
                if over { ACCENT } else { TEXT },
            );
            if let Some(n) = pages {
                let group = groups[n];
                let pager = Rect::from_min_max(title.right_top(), area.max);
                painter.text(
                    pager.center(),
                    Align2::CENTER_CENTER,
                    format!("{}/{}", group.page + 1, group.count),
                    bold(12.),
                    TEXT,
                );
                for (x, arrow, next) in [
                    (pager.left() + 13., "‹", group.count - 1),
                    (pager.right() - 13., "›", 1),
                ] {
                    let button =
                        Rect::from_center_size(egui::pos2(x, pager.center().y), vec2(26., 26.));
                    if hit.is_none() && cursor.is_some_and(|p| button.contains(p)) {
                        let page = (group.page + next) % group.count;
                        hit = Some(Hit::Page(n, page));
                        painter.rect_filled(button, 6., SELECTED);
                    }
                    painter.text(
                        button.center(),
                        Align2::CENTER_CENTER,
                        arrow,
                        bold(18.),
                        ACCENT,
                    );
                }
            }
        }
        if hit.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand)
        }
        hit
    }
}
