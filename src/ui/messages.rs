use super::*;
use egui::{Align, FontId, Layout, TextFormat, text::LayoutJob};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

fn copy_button(ui: &mut egui::Ui, text: &str) {
    let id = ui.next_auto_id().with("copied");
    let copied = ui
        .data(|data| data.get_temp::<Instant>(id))
        .is_some_and(|at| at.elapsed().as_millis() < 1500);
    let icon = if copied { Icon::Check } else { Icon::Copy };
    if icon
        .button(
            ui,
            if copied {
                t!("Copied", "Đã sao chép")
            } else {
                t!("Copy", "Sao chép")
            },
            copied,
        )
        .clicked()
    {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|data| data.insert_temp(id, Instant::now()));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1550));
    }
}

pub(super) fn user(ui: &mut egui::Ui, text: &str, files: &[Attachment]) {
    let width = ui.available_width() * 0.81;
    ui.add_space(10.);
    ui.with_layout(Layout::top_down(Align::Max), |ui| {
        egui::Frame::NONE
            .fill(HOVER)
            .corner_radius(17.)
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.set_max_width(width);
                if !text.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(text).size(15.5).color(TEXT))
                            .halign(Align::Min)
                            .wrap()
                            .selectable(true),
                    );
                }
                for file in files {
                    ui.label(
                        RichText::new(format!("+ {}", file.name))
                            .size(13.)
                            .color(ACCENT),
                    );
                }
            });
        if !text.is_empty() {
            copy_button(ui, text)
        }
    });
}
pub(super) fn assistant(ui: &mut egui::Ui, role: &Role, text: &str) {
    let name = if matches!(role.name.as_str(), DIRECT | "claude") {
        role.engine.label()
    } else {
        &role.name
    };
    ui.horizontal(|ui| {
        icons::logo(ui, 23.);
        ui.label(RichText::new(name).font(bold(14.5)).color(TEXT));
    });
    rich_text(ui, text);
    copy_button(ui, text);
    ui.add_space(5.);
}

fn paragraph(ui: &mut egui::Ui, job: &mut LayoutJob, spans: &mut Vec<links::Span>) {
    if job.text.is_empty() {
        return;
    }
    links::paragraph(ui, std::mem::take(job), std::mem::take(spans));
}

fn code_block(ui: &mut egui::Ui, language: &str, text: &str) {
    egui::Frame::NONE
        .fill(PANEL)
        .corner_radius(12.)
        .inner_margin(egui::Margin::symmetric(14, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if language.is_empty() {
                        t!("Code", "Mã")
                    } else {
                        language
                    })
                    .font(bold(13.))
                    .color(MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    copy_button(ui, text)
                });
            });
            ui.add(
                egui::Label::new(
                    RichText::new(text.trim_end_matches('\n'))
                        .monospace()
                        .size(14.)
                        .color(TEXT),
                )
                .wrap()
                .selectable(true),
            );
            ui.add_space(4.);
        });
}

pub(super) fn rich_text(ui: &mut egui::Ui, text: &str) {
    let mut job = LayoutJob::default();
    let (mut strong, mut heading, mut italic) = (false, false, false);
    let mut code = None;
    let mut snippet = String::new();
    let mut lists = Vec::new();
    let mut destination = None;
    let mut spans = Vec::new();
    for piece in Parser::new(text) {
        let mut inline = false;
        let run = match piece {
            Event::Start(Tag::Heading { .. }) => {
                heading = true;
                continue;
            }
            Event::End(TagEnd::Heading(_)) => {
                paragraph(ui, &mut job, &mut spans);
                heading = false;
                continue;
            }
            Event::Start(Tag::Link { dest_url, .. })
                if !dest_url.contains("://") && !dest_url.starts_with('#') =>
            {
                destination = Some((job.text.len(), dest_url));
                continue;
            }
            Event::End(TagEnd::Link) => {
                if let Some((start, path)) = destination.take()
                    && spans.len() < 64
                    && start < job.text.len()
                    && !path.is_empty()
                {
                    spans.push((
                        start..job.text.len(),
                        links::Target::parse(&path.replace("%20", " ")),
                    ));
                }
                continue;
            }
            Event::Start(Tag::Strong) => {
                strong = true;
                continue;
            }
            Event::End(TagEnd::Strong) => {
                strong = false;
                continue;
            }
            Event::Start(Tag::Emphasis) => {
                italic = true;
                continue;
            }
            Event::End(TagEnd::Emphasis) => {
                italic = false;
                continue;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                paragraph(ui, &mut job, &mut spans);
                code = Some(match kind {
                    CodeBlockKind::Fenced(lang) => lang.into_string(),
                    CodeBlockKind::Indented => String::new(),
                });
                continue;
            }
            Event::End(TagEnd::CodeBlock) => {
                code_block(ui, &code.take().unwrap_or_default(), &snippet);
                snippet.clear();
                continue;
            }
            Event::Start(Tag::List(n)) => {
                paragraph(ui, &mut job, &mut spans);
                lists.push(n);
                continue;
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                continue;
            }
            Event::Start(Tag::Item) => {
                let indent = "    ".repeat(lists.len().saturating_sub(1).min(8));
                if let Some(Some(n)) = lists.last_mut() {
                    let label = format!("{indent}{n}.  ");
                    *n += 1;
                    label.into()
                } else {
                    format!("{indent}•   ").into()
                }
            }
            Event::End(TagEnd::Item) | Event::End(TagEnd::Paragraph) => {
                paragraph(ui, &mut job, &mut spans);
                continue;
            }
            Event::HardBreak | Event::SoftBreak => "\n".into(),
            Event::Text(t) if code.is_some() => {
                snippet.push_str(&t);
                continue;
            }
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => t,
            Event::Code(t) => {
                inline = true;
                t
            }
            Event::Rule => {
                paragraph(ui, &mut job, &mut spans);
                ui.separator();
                continue;
            }
            _ => continue,
        };
        let fmt = TextFormat {
            font_id: if inline {
                FontId::monospace(14.)
            } else if heading {
                bold(18.)
            } else if strong {
                bold(15.5)
            } else {
                FontId::proportional(15.5)
            },
            line_height: Some(if heading { 28. } else { 23. }),
            color: if inline { ACCENT } else { TEXT },
            background: if inline { FIELD } else { Color32::TRANSPARENT },
            italics: italic,
            ..Default::default()
        };
        job.append(&run, 0., fmt);
    }
    paragraph(ui, &mut job, &mut spans);
}
