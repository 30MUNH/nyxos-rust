use super::*;
use egui::{Pos2, Rect, Response, Sense, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Panel,
    Compose,
    Search,
    Office,
    Activity,
    Chart,
    Team,
    Settings,
    Chat,
    Folder,
    Left,
    Right,
    Up,
    Down,
    Close,
    More,
    Attach,
    Send,
    Stop,
    Split,
    Copy,
    Sun,
    Moon,
    Lock,
    Clock,
    Target,
    Filter,
    Home,
    Labels,
    Bell,
    Pin,
    Check,
    ArrowDown,
}

impl Icon {
    pub fn paint(self, ui: &egui::Ui, at: Pos2, size: f32, color: Color32) {
        let painter = ui.painter();
        let k = size / 24.;
        let p = |x: f32, y: f32| at + vec2(x - 12., y - 12.) * k;
        let pen = Stroke::new((1.85 * k).max(1.3), color);
        let circle = |x, y, r| {
            painter.circle_stroke(p(x, y), r * k, pen);
        };
        let line = |points: &[(f32, f32)]| {
            painter.add(egui::Shape::line(
                points.iter().map(|&(x, y)| p(x, y)).collect(),
                pen,
            ));
        };
        let rect = |x, y, w, h| {
            painter.rect_stroke(
                Rect::from_min_size(p(x, y), vec2(w, h) * k),
                3. * k,
                pen,
                StrokeKind::Middle,
            );
        };
        match self {
            Self::Panel | Self::Split => {
                rect(2., 4., 20., 16.);
                let x = if matches!(self, Self::Split) { 14. } else { 9. };
                line(&[(x, 4.), (x, 20.)]);
            }
            Self::Compose => {
                line(&[
                    (12., 4.),
                    (5., 4.),
                    (3., 6.),
                    (3., 19.),
                    (5., 21.),
                    (18., 21.),
                    (20., 19.),
                    (20., 12.),
                ]);
                line(&[
                    (18., 2.),
                    (21., 5.),
                    (12., 14.),
                    (8., 15.),
                    (9., 11.),
                    (18., 2.),
                ]);
            }
            Self::Search => {
                circle(10., 10., 7.);
                line(&[(15., 15.), (21., 21.)])
            }
            Self::Office => {
                line(&[
                    (12., 2.),
                    (21., 7.),
                    (21., 17.),
                    (12., 22.),
                    (3., 17.),
                    (3., 7.),
                    (12., 2.),
                ]);
                line(&[(3., 7.), (12., 12.), (21., 7.)]);
                line(&[(12., 12.), (12., 22.)]);
            }
            Self::Activity => line(&[
                (1., 12.),
                (6., 12.),
                (10., 3.),
                (14., 21.),
                (18., 12.),
                (23., 12.),
            ]),
            Self::Chart => {
                for (x, y) in [(5., 13.), (12., 4.), (19., 9.)] {
                    rect(x - 1.3, y, 2.6, 20. - y)
                }
            }
            Self::Team => {
                circle(9., 8., 3.7);
                circle(17., 9., 2.6);
                line(&[
                    (2., 20.),
                    (2., 18.),
                    (4., 15.),
                    (7., 14.),
                    (11., 14.),
                    (14., 15.),
                    (16., 18.),
                    (16., 20.),
                ]);
                line(&[(17., 14.), (20., 15.), (22., 18.), (22., 20.)]);
            }
            Self::Settings => {
                for (x, y) in [(8., 6.), (16., 12.), (10., 18.)] {
                    line(&[(2., y), (x - 2., y)]);
                    circle(x, y, 2.);
                    line(&[(x + 2., y), (22., y)])
                }
            }
            Self::Chat => line(&[
                (4., 21.),
                (5., 16.),
                (3., 14.),
                (2., 10.),
                (3., 7.),
                (6., 4.),
                (10., 3.),
                (15., 3.),
                (19., 5.),
                (21., 8.),
                (21., 13.),
                (19., 16.),
                (16., 18.),
                (10., 18.),
                (4., 21.),
            ]),
            Self::Folder => line(&[
                (2., 7.),
                (2., 5.),
                (4., 4.),
                (9., 4.),
                (12., 7.),
                (20., 7.),
                (22., 9.),
                (22., 18.),
                (20., 20.),
                (4., 20.),
                (2., 18.),
                (2., 7.),
            ]),
            Self::Left => line(&[(15., 5.), (8., 12.), (15., 19.)]),
            Self::Right => line(&[(9., 5.), (16., 12.), (9., 19.)]),
            Self::Up => line(&[(5., 15.), (12., 8.), (19., 15.)]),
            Self::Down => line(&[(5., 9.), (12., 16.), (19., 9.)]),
            Self::Close => {
                line(&[(6., 6.), (18., 18.)]);
                line(&[(6., 18.), (18., 6.)])
            }
            Self::More => {
                for x in [5., 12., 19.] {
                    painter.circle_filled(p(x, 12.), 1.55 * k, color);
                }
            }
            Self::Attach => line(&[
                (19., 11.),
                (10., 20.),
                (7., 21.),
                (4., 20.),
                (2., 17.),
                (2., 14.),
                (4., 11.),
                (13., 2.),
                (16., 2.),
                (18., 4.),
                (18., 7.),
                (9., 16.),
                (7., 16.),
                (6., 14.),
                (13., 7.),
            ]),
            Self::Send => {
                line(&[(5., 11.), (12., 4.), (19., 11.)]);
                line(&[(12., 4.), (12., 21.)])
            }
            Self::ArrowDown => {
                line(&[(5., 13.), (12., 20.), (19., 13.)]);
                line(&[(12., 20.), (12., 3.)])
            }
            Self::Stop => {
                painter.rect_filled(Rect::from_center_size(at, vec2(12., 12.) * k), 2., color);
            }
            Self::Copy => {
                rect(8., 8., 13., 13.);
                line(&[
                    (15., 5.),
                    (15., 3.),
                    (5., 3.),
                    (3., 5.),
                    (3., 15.),
                    (5., 15.),
                ])
            }
            Self::Sun | Self::Target => {
                let sun = matches!(self, Self::Sun);
                if sun {
                    circle(12., 12., 4.5)
                } else {
                    circle(12., 12., 8.);
                    circle(12., 12., 2.3)
                }
                for i in 0..if sun { 8 } else { 4 } {
                    let angle = i as f32 * std::f32::consts::PI / if sun { 4. } else { 2. };
                    let dir = vec2(angle.cos(), angle.sin()) * k;
                    painter.line_segment([at + dir * 7.8, at + dir * 11.], pen);
                }
            }
            Self::Moon => line(&[
                (10., 2.),
                (8., 6.),
                (9., 11.),
                (13., 15.),
                (17., 16.),
                (21., 15.),
                (19., 19.),
                (14., 22.),
                (9., 21.),
                (4., 17.),
                (2., 12.),
                (4., 6.),
                (10., 2.),
            ]),
            Self::Lock => {
                rect(4., 10., 16., 11.);
                line(&[
                    (7., 10.),
                    (7., 7.),
                    (8., 4.),
                    (10., 3.),
                    (14., 3.),
                    (16., 4.),
                    (17., 7.),
                    (17., 10.),
                ]);
                line(&[(12., 14.), (12., 17.)]);
            }
            Self::Clock => {
                circle(12., 12., 9.);
                line(&[(12., 6.), (12., 12.), (16., 15.)])
            }
            Self::Filter => line(&[
                (2., 4.),
                (22., 4.),
                (14., 13.),
                (14., 19.),
                (10., 21.),
                (10., 13.),
                (2., 4.),
            ]),
            Self::Home => {
                line(&[(2., 11.), (12., 3.), (22., 11.)]);
                line(&[
                    (5., 9.),
                    (5., 20.),
                    (10., 20.),
                    (10., 14.),
                    (14., 14.),
                    (14., 20.),
                    (19., 20.),
                    (19., 9.),
                ])
            }
            Self::Labels => {
                rect(2., 5., 20., 14.);
                line(&[(6., 10.), (18., 10.)]);
                line(&[(6., 14.), (13., 14.)])
            }
            Self::Bell => {
                line(&[
                    (4., 17.),
                    (6., 14.),
                    (6., 9.),
                    (7., 6.),
                    (10., 4.),
                    (14., 4.),
                    (17., 6.),
                    (18., 9.),
                    (18., 14.),
                    (20., 17.),
                    (4., 17.),
                ]);
                line(&[(10., 20.), (12., 21.), (14., 20.)])
            }
            Self::Pin => {
                line(&[
                    (9., 3.),
                    (21., 15.),
                    (17., 15.),
                    (13., 18.),
                    (6., 11.),
                    (9., 7.),
                    (9., 3.),
                ]);
                line(&[(9., 15.), (3., 21.)])
            }
            Self::Check => line(&[(3., 12.), (9., 18.), (21., 5.)]),
        }
    }
    pub fn button(self, ui: &mut egui::Ui, name: &str, selected: bool) -> Response {
        let (rect, r) = ui.allocate_exact_size(vec2(32., 32.), Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name)
        });
        let over = r.hovered() || r.has_focus();
        if selected || over {
            ui.painter()
                .rect_filled(rect, 8., if selected { SELECTED } else { HOVER });
        }
        self.paint(
            ui,
            rect.center(),
            18.,
            if selected {
                ACCENT
            } else if over {
                TEXT
            } else {
                SECONDARY
            },
        );
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
    }
}
pub(super) fn private_badge(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(16., 18.), Sense::hover());
    Icon::Lock.paint(ui, rect.center(), 16., ACCENT);
    ui.colored_label(ACCENT, t!("Private", "Riêng"))
        .on_hover_text(t!(
            "Read-only · Profile on this machine",
            "Chỉ đọc · Hồ sơ trên máy này"
        ));
}

pub(super) fn logo(ui: &mut egui::Ui, size: f32) {
    ui.add(
        egui::Image::from_bytes("bytes://nyx.png", include_bytes!("../../assets/nyxos.png"))
            .fit_to_exact_size(vec2(size, size)),
    );
}

pub(super) fn text_line(
    ui: &egui::Ui,
    mut rect: Rect,
    label: &str,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let mut job =
        egui::text::LayoutJob::simple_singleline(label.replace(['\n', '\r'], " "), font, color);
    job.wrap.max_width = rect.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let top = rect.left_center() - vec2(0., galley.size().y / 2.);
    let width = galley.size().x;
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(top, galley, color);
    rect.set_width(width.min(rect.width()));
    rect
}
pub(super) fn clickable(ui: &egui::Ui, rect: Rect, id: egui::Id, name: &str) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name));
    response
}
