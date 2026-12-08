use crate::locale::tr;
use crate::icon::Icon;
use crate::{EditorApp, MUTED};
use egui::{Color32, RichText};
use flopr_core::LogLevel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogFilter {
    All,
    Info,
    Warn,
    Error,
}

impl EditorApp {
    pub(crate) fn draw_console(&mut self, ui: &mut egui::Ui) {
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                Icon::Search.show(ui, MUTED);
                ui.add(
                    egui::TextEdit::singleline(&mut self.log_search)
                        .hint_text(tr("Filter logs…"))
                        .desired_width(ui.available_width()),
                );
            },
            |ui| {
                for (level, label) in [
                    (LogFilter::Error, "Error"),
                    (LogFilter::Warn, "Warn"),
                    (LogFilter::Info, "Info"),
                    (LogFilter::All, "All"),
                ] {
                    ui.selectable_value(&mut self.log_filter, level, label);
                }
            },
        );
        ui.add_space(3.0);
        let query = self.log_search.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut visible = false;
                for entry in &self.runtime.world.logs {
                    let (level, label, color) = match entry.level {
                        LogLevel::Info => {
                            (LogFilter::Info, "INFO", Color32::from_rgb(147, 188, 249))
                        }
                        LogLevel::Warn => {
                            (LogFilter::Warn, "WARN", Color32::from_rgb(238, 191, 104))
                        }
                        LogLevel::Error => {
                            (LogFilter::Error, "ERROR", Color32::from_rgb(251, 143, 157))
                        }
                    };
                    if self.log_filter != LogFilter::All && self.log_filter != level {
                        continue;
                    }
                    if !query.is_empty()
                        && !entry.source.to_lowercase().contains(&query)
                        && !entry.message.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    visible = true;
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [49.0, 17.0],
                            egui::Label::new(RichText::new(label).small().monospace().color(color)),
                        );
                        ui.label(
                            RichText::new(format!("[{}] {}", entry.source, entry.message))
                                .monospace(),
                        )
                        .on_hover_text(format!("Tick {}", entry.tick));
                    });
                }
                if !visible {
                    ui.weak(if self.runtime.world.logs.is_empty() {
                        "No logs yet"
                    } else {
                        "No matching logs"
                    });
                }
            });
    }
}
