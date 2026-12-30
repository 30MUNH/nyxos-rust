use super::*;
use crate::history::{self, Message};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct History {
    current: Option<u64>,
    pending: Option<Receiver<Result<Vec<Message>>>>,
    cancel: Arc<AtomicBool>,
    items: Vec<Message>,
    trace: Option<bool>,
    query: String,
    matches: Vec<usize>,
    visible: usize,
    error: Option<String>,
}
impl History {
    fn start(&mut self, session: &Session, data: &std::path::Path, ctx: &egui::Context) {
        self.cancel.store(true, Ordering::Relaxed);
        *self = Self {
            current: Some(session.id),
            visible: 12,
            ..Self::default()
        };
        let Some(source) = session.snapshot.clone() else {
            return;
        };
        let root = data.to_path_buf();
        let cancel = self.cancel.clone();
        self.pending = Some(background(ctx, move || {
            history::load_cancellable(&source.file(&root)?, source.engine, &cancel)
        }));
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        s: &Session,
        data: &std::path::Path,
        trace: bool,
        query: &str,
    ) {
        if self.current != Some(s.id) {
            self.start(s, data, ui.ctx())
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(items)) => self.items = items,
                Ok(Err(err)) => self.error = Some(err.to_string()),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.small(t!("Loading history…", "Đang tải lịch sử…"));
                    return;
                }
                Err(_) => {
                    self.error = Some(
                        t!(
                            "Reading the conversation was interrupted",
                            "Đọc hội thoại bị gián đoạn"
                        )
                        .into(),
                    )
                }
            }
            self.pending = None;
        }
        if let Some(error) = &self.error {
            ui.colored_label(RED, error);
            if ui.button(t!("Read again", "Đọc lại")).clicked() {
                self.start(s, data, ui.ctx())
            }
            return;
        }
        if self.items.is_empty() {
            return;
        }
        let query = if trace { query } else { "" };
        if self.trace != Some(trace) || self.query != query {
            self.trace = Some(trace);
            query.clone_into(&mut self.query);
            let filter = sessions::folded(query);
            self.matches.clear();
            for (index, item) in self.items.iter().enumerate() {
                if (trace || item.kind != "tool")
                    && (filter.is_empty() || sessions::folded(&item.text).contains(&filter))
                {
                    self.matches.push(index);
                }
            }
        }
        let start = self.matches.len().saturating_sub(self.visible);
        if start > 0 {
            ui.horizontal(|ui| {
                if ui.button(t!("↑ Older messages", "↑ Tin cũ hơn")).clicked() {
                    self.visible += 24
                }
                ui.weak(tf!("{start} more messages", "Còn {start} tin"));
            });
        }
        for &index in &self.matches[start..] {
            let item = &self.items[index];
            ui.push_id(("past", index), |ui| {
                if item.kind == "tool" {
                    ui.small(RichText::new(&item.text).color(GREEN));
                    return;
                }
                if item.kind == "user" {
                    messages::user(ui, &item.text, &[]);
                } else {
                    messages::assistant(ui, &s.role, &item.text);
                }
            });
        }
    }
}
