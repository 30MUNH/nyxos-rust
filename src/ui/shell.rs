use super::*;
use crate::terminal::{Terminal, encode};
use egui::{
    Event, FontId, Stroke, TextFormat, text::LayoutJob, text_selection::LabelSelectionState,
};

fn focus_id() -> egui::Id {
    egui::Id::unique("terminal-screen")
}
pub(super) fn focus(ui: &egui::Ui) {
    ui.memory_mut(|m| m.request_focus(focus_id()));
}
/// Takes keys before the app's own shortcuts, so Ctrl+J or Escape reach the
/// program. Ctrl+Shift combinations and F11 still belong to the app.
pub(super) fn capture(ctx: &egui::Context, input: &mut egui::RawInput, keys: &mut Vec<Event>) {
    if !ctx.memory(|m| m.has_focus(focus_id())) {
        return;
    }
    let selected = ctx
        .with_plugin(|state: &mut LabelSelectionState| state.has_selection())
        .unwrap_or(false);
    let mut shift = ctx.input(|i| i.modifiers.shift);
    input.events.retain(|event| {
        let take = match event {
            Event::ModifiersChanged(modifiers) => {
                shift = modifiers.shift;
                false
            }
            Event::Text(_) | Event::Paste(_) | Event::Cut => true,
            Event::Copy => !shift && !selected && !cfg!(target_os = "macos"),
            Event::Ime(_) => true,
            Event::Key { key, modifiers, .. } => {
                *key != Key::F11 && !(modifiers.ctrl && modifiers.shift) && !modifiers.mac_cmd
            }
            _ => false,
        };
        if take {
            keys.push(event.clone());
        }
        !take
    });
}
fn send(shell: &mut Terminal, events: Vec<Event>, alt: bool) -> Result<()> {
    let mut bytes = Vec::new();
    for event in events {
        match event {
            Event::Text(text) | Event::Ime(egui::ImeEvent::Commit(text)) => {
                if alt && !cfg!(target_os = "macos") {
                    bytes.push(0x1b);
                }
                bytes.extend(text.bytes());
            }
            Event::Paste(text) => {
                // A pasted end marker could make the rest look typed.
                let text = text
                    .replace("\r\n", "\r")
                    .replace('\n', "\r")
                    .replace('\x1b', "");
                if shell.screen().bracketed_paste() {
                    bytes.extend(format!("\x1b[200~{text}\x1b[201~").bytes());
                } else {
                    bytes.extend(text.bytes());
                }
            }
            Event::Copy => bytes.push(3),
            Event::Cut => bytes.push(24),
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => bytes.extend(
                encode(key, modifiers, shell.screen().application_cursor()).unwrap_or_default(),
            ),
            _ => {}
        }
    }
    if bytes.is_empty() {
        return Ok(());
    }
    shell.follow();
    shell.send(bytes)
}
fn color(color: vt100::Color, default: Color32, bold: bool) -> Color32 {
    const BASE: [u32; 16] = [
        0x3b4048, 0xf07178, 0x7fd88f, 0xe5c07b, 0x6cb2ff, 0xc792ea, 0x56c8d8, 0xc8ccd4, 0x7f8794,
        0xff8b92, 0x9be9a8, 0xffd68a, 0x8cc4ff, 0xd9a9f5, 0x7fe0ec, 0xffffff,
    ];
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(n @ 0..=15) => {
            let n = if bold && n < 8 { n + 8 } else { n };
            let [_, r, g, b] = BASE[n as usize].to_be_bytes();
            Color32::from_rgb(r, g, b)
        }
        vt100::Color::Idx(n @ 16..=231) => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            let n = n - 16;
            Color32::from_rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        vt100::Color::Idx(n) => Color32::from_gray(8 + (n - 232) * 10),
    }
}
fn layout(screen: &vt100::Screen, font: &FontId, focused: bool) -> LayoutJob {
    let (rows, cols) = screen.size();
    let cursor =
        (screen.scrollback() == 0 && !screen.hide_cursor()).then(|| screen.cursor_position());
    let mut job = LayoutJob::default();
    let mut run = String::new();
    let mut last = TextFormat::default();
    for row in 0..rows.get() {
        for col in 0..cols.get() {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let mut fg = color(cell.fgcolor(), TEXT, cell.bold());
            let mut bg = color(cell.bgcolor(), Color32::TRANSPARENT, false);
            if cell.dim() {
                fg = fg.gamma_multiply(0.6);
            }
            let here = cursor == Some((row, col));
            if cell.inverse() != (here && focused) {
                (fg, bg) = (if bg.a() == 0 { PANEL } else { bg }, fg);
            } else if here {
                bg = HOVER;
            }
            let format = TextFormat {
                font_id: font.clone(),
                color: fg,
                background: bg,
                italics: cell.italic(),
                underline: if cell.underline() {
                    Stroke::new(1_f32, fg)
                } else {
                    Stroke::NONE
                },
                ..Default::default()
            };
            if format != last {
                job.append(&run, 0., last);
                run.clear();
                last = format;
            }
            run.push_str(if cell.has_contents() {
                cell.contents()
            } else {
                " "
            });
        }
        if row + 1 < rows.get() {
            run.push('\n');
        }
    }
    job.append(&run, 0., last);
    job
}
/// Unsmoothed, so one wheel step scrolls the shell once.
fn wheel(input: &egui::InputState, page: f32) -> f32 {
    input
        .events
        .iter()
        .filter_map(|event| match event {
            Event::MouseWheel { unit, delta, .. } => Some(
                delta.y
                    * match unit {
                        egui::MouseWheelUnit::Point => 1.,
                        egui::MouseWheelUnit::Line => 40.,
                        egui::MouseWheelUnit::Page => page,
                    },
            ),
            _ => None,
        })
        .sum()
}
/// Draws the shell and passes it the captured keys.
pub(super) fn show(ui: &mut egui::Ui, shell: &mut Terminal, keys: Vec<Event>) -> Result<()> {
    let id = focus_id();
    let font = FontId::monospace(13.);
    // Laid out text snaps to pixels, so measure a full line instead of one glyph.
    let cell = ui.fonts_mut(|f| {
        let line = f.layout_no_wrap("M".repeat(100), font.clone(), TEXT);
        egui::vec2(line.size().x / 100., f.row_height(&font))
    });
    let (rect, _) = ui.allocate_exact_size(
        ui.available_size().max(cell * egui::vec2(20., 4.)),
        egui::Sense::hover(),
    );
    ui.interact(rect, id, egui::Sense::focusable_noninteractive());
    shell.resize(
        (rect.height() / cell.y) as u16,
        (rect.width() / cell.x) as u16,
    );
    let (pressed, pointer, wheel, alt) = ui.input(|i| {
        (
            i.pointer.any_pressed(),
            i.pointer.interact_pos(),
            wheel(i, rect.height()),
            i.modifiers.alt,
        )
    });
    let inside = pointer.is_some_and(|p| rect.contains(p)) && ui.ui_contains_pointer();
    if pressed {
        ui.memory_mut(|m| {
            if inside {
                m.request_focus(id)
            } else {
                m.surrender_focus(id)
            }
        });
    }
    let mut result = send(shell, keys, alt);
    if inside && wheel != 0. {
        let lines = (wheel / cell.y).abs().ceil().copysign(wheel) as i32;
        result = result.and(shell.scroll(lines));
    }
    let focused = ui.memory(|m| m.has_focus(id));
    let job = layout(shell.screen(), &font, focused);
    let mut area = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    area.set_clip_rect(rect.intersect(ui.clip_rect()));
    area.add(egui::Label::new(job).extend().selectable(true));
    if focused {
        let (row, col) = shell.screen().cursor_position();
        let at = rect.min + cell * egui::vec2(col.into(), row.into());
        // Lets Vietnamese and other input methods compose at the cursor.
        ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Terminal,
                should_interrupt_composition: false,
                rect,
                cursor_rect: egui::Rect::from_min_size(at, cell),
            })
        });
    }
    result
}
