use egui::{Color32, Pos2, RichText, Stroke, Vec2};
use std::collections::VecDeque;

const HISTORY_LEN: usize = 120;

#[derive(Clone, Copy, Default)]
pub(crate) struct FrameSample {
    pub frame_ms: f32,
    pub sim_ms: f32,
    pub render_ms: f32,
    pub entities: usize,
    pub particles: usize,
}

pub(crate) struct ProfilerState {
    pub samples: VecDeque<FrameSample>,
}

impl Default for ProfilerState {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(HISTORY_LEN),
        }
    }
}

impl ProfilerState {
    pub fn push(&mut self, sample: FrameSample) {
        if self.samples.len() >= HISTORY_LEN {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn draw(&self, ui: &mut egui::Ui, playing: bool) {
        let latest = self.samples.back().copied().unwrap_or_default();
        let avg_frame = if self.samples.is_empty() {
            0.0
        } else {
            self.samples.iter().map(|s| s.frame_ms).sum::<f32>() / self.samples.len() as f32
        };
        let avg_sim = if self.samples.is_empty() {
            0.0
        } else {
            self.samples.iter().map(|s| s.sim_ms).sum::<f32>() / self.samples.len() as f32
        };
        let avg_render = if self.samples.is_empty() {
            0.0
        } else {
            self.samples.iter().map(|s| s.render_ms).sum::<f32>() / self.samples.len() as f32
        };
        let max_ms = self
            .samples
            .iter()
            .map(|s| s.frame_ms)
            .fold(16.67f32, f32::max);

        ui.horizontal_wrapped(|ui| {
            let status = if playing { "PLAY" } else { "EDIT" };
            ui.label(RichText::new(format!("[{status}]")).strong());
            ui.separator();
            ui.label(format!(
                "Frame: {:.2} ms (avg {:.2} ms)",
                latest.frame_ms, avg_frame
            ));
            ui.separator();
            ui.colored_label(
                Color32::from_rgb(100, 210, 150),
                format!("Sim: {:.2} ms (avg {:.2})", latest.sim_ms, avg_sim),
            );
            ui.separator();
            ui.colored_label(
                Color32::from_rgb(110, 175, 250),
                format!("Render: {:.2} ms (avg {:.2})", latest.render_ms, avg_render),
            );
            ui.separator();
            ui.label(format!(
                "Entities: {} | Particles: {}",
                latest.entities, latest.particles
            ));
        });

        ui.add_space(4.0);
        let avail = ui.available_size();
        let graph_size = Vec2::new(avail.x.max(120.0), avail.y.max(48.0));
        let (rect, _) = ui.allocate_exact_size(graph_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 20, 28));
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::from_rgb(42, 48, 62)),
            egui::StrokeKind::Inside,
        );

        let y_16 = rect.bottom() - (16.67 / max_ms).clamp(0.0, 1.0) * rect.height();
        painter.line_segment(
            [Pos2::new(rect.left(), y_16), Pos2::new(rect.right(), y_16)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(240, 180, 70, 90)),
        );

        let count = self.samples.len();
        if count > 1 {
            let step_x = rect.width() / (HISTORY_LEN.saturating_sub(1) as f32);
            let mut frame_pts = Vec::with_capacity(count);
            let mut sim_pts = Vec::with_capacity(count);
            let mut render_pts = Vec::with_capacity(count);
            for (i, s) in self.samples.iter().enumerate() {
                let x = rect.left() + i as f32 * step_x;
                let fy = rect.bottom() - (s.frame_ms / max_ms).clamp(0.0, 1.0) * rect.height();
                let sy = rect.bottom() - (s.sim_ms / max_ms).clamp(0.0, 1.0) * rect.height();
                let ry = rect.bottom() - (s.render_ms / max_ms).clamp(0.0, 1.0) * rect.height();
                frame_pts.push(Pos2::new(x, fy));
                sim_pts.push(Pos2::new(x, sy));
                render_pts.push(Pos2::new(x, ry));
            }
            painter.add(egui::Shape::line(
                frame_pts,
                Stroke::new(1.5, Color32::from_rgb(220, 225, 240)),
            ));
            painter.add(egui::Shape::line(
                render_pts,
                Stroke::new(1.5, Color32::from_rgb(110, 175, 250)),
            ));
            painter.add(egui::Shape::line(
                sim_pts,
                Stroke::new(1.5, Color32::from_rgb(100, 210, 150)),
            ));
        }
    }
}
