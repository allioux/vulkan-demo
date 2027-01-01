//! Performance window.

use std::fmt::Write as _;
use std::time::Duration;

use engine::RenderStats;

use crate::audio::Volume;

/// Averages make the numbers readable, so the text changes only a few times per second.
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);

const BACKGROUND_OPACITY: f32 = 0.75;

pub(crate) struct StatsOverlay {
    visible: bool,
    device_name: String,
    frames: u32,
    elapsed: Duration,
    slowest: Duration,
    gpu_total: Duration,
    gpu_samples: u32,
    text: String,
}

impl StatsOverlay {
    pub(crate) fn new(device_name: String) -> Self {
        Self {
            visible: true,
            device_name,
            frames: 0,
            elapsed: Duration::ZERO,
            slowest: Duration::ZERO,
            gpu_total: Duration::ZERO,
            gpu_samples: 0,
            text: "Measuring...".to_owned(),
        }
    }

    pub(crate) fn toggle(&mut self) {
        self.visible = !self.visible;
        self.reset();
    }

    pub(crate) fn show(&self, ui: &egui::Ui, volume: Option<&mut Volume>) {
        if !self.visible {
            return;
        }
        let style = ui.style();
        let frame = egui::Frame::window(style)
            .fill(style.visuals.window_fill.gamma_multiply(BACKGROUND_OPACITY))
            .stroke(egui::Stroke::NONE)
            .shadow(egui::Shadow::NONE);
        egui::Window::new("Performance")
            .frame(frame)
            .title_bar(false)
            .resizable(false)
            .default_pos([8.0, 8.0])
            .show(ui.ctx(), |ui| {
                let text = egui::RichText::new(&self.text)
                    .monospace()
                    .color(egui::Color32::WHITE);
                ui.add(egui::Label::new(text).extend().selectable(false));
                if let Some(volume) = volume {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut volume.muted, "Mute");
                        let slider = egui::Slider::new(&mut volume.level, 0.0..=1.0)
                            .show_value(false)
                            .text("Volume");
                        ui.add_enabled(!volume.muted, slider);
                    });
                }
            });
    }

    /// Adds one frame and returns whether the text is due for a refresh.
    pub(crate) fn add_frame(&mut self, frame: Duration, gpu: Option<Duration>) -> bool {
        self.frames += 1;
        self.elapsed += frame;
        self.slowest = self.slowest.max(frame);
        if let Some(gpu) = gpu {
            self.gpu_total += gpu;
            self.gpu_samples += 1;
        }
        self.elapsed >= REFRESH_INTERVAL
    }

    /// Formats the frames added since the last call and starts a new interval.
    pub(crate) fn refresh(&mut self, stats: &RenderStats) {
        let mean = self.elapsed.as_secs_f64() / f64::from(self.frames.max(1));
        let mut text = format!(
            "{:.0} FPS  {:.1} ms  max {:.1} ms\n",
            1.0 / mean.max(f64::EPSILON),
            mean * 1e3,
            self.slowest.as_secs_f64() * 1e3
        );
        // Writing to a String cannot fail.
        let _ = if self.gpu_samples > 0 {
            let gpu = self.gpu_total.as_secs_f64() / f64::from(self.gpu_samples);
            let load = (gpu / mean.max(f64::EPSILON) * 100.0).min(100.0);
            writeln!(text, "GPU  {:.2} ms  {load:.0}% of frame", gpu * 1e3)
        } else {
            writeln!(text, "GPU  n/a")
        };
        let _ = match stats.memory {
            Some(memory) => writeln!(
                text,
                "VRAM {} / {} MiB",
                memory.used >> 20,
                memory.budget >> 20
            ),
            None => writeln!(text, "VRAM n/a"),
        };
        let _ = writeln!(text, "MSAA {}x", stats.msaa_sample_count);
        let _ = write!(
            text,
            "{} draws  {} triangles\n{}x{}  {}",
            stats.draw_calls, stats.triangles, stats.width, stats.height, self.device_name
        );
        self.reset();
        self.text = text;
    }

    fn reset(&mut self) {
        self.frames = 0;
        self.elapsed = Duration::ZERO;
        self.slowest = Duration::ZERO;
        self.gpu_total = Duration::ZERO;
        self.gpu_samples = 0;
    }
}

#[cfg(test)]
mod tests {
    use engine::MemoryUsage;

    use super::*;

    const STATS: RenderStats = RenderStats {
        gpu_frame_time: None,
        memory: Some(MemoryUsage {
            used: 512 << 20,
            budget: 7000 << 20,
        }),
        draw_calls: 12,
        triangles: 3456,
        width: 1024,
        height: 768,
        msaa_sample_count: 4,
    };

    #[test]
    fn averages_frames_between_refreshes() {
        let mut overlay = StatsOverlay::new("Test GPU".to_owned());
        let gpu = Some(Duration::from_millis(50));
        assert!(!overlay.add_frame(Duration::from_millis(100), gpu));
        assert!(!overlay.add_frame(Duration::from_millis(100), gpu));
        assert!(overlay.add_frame(Duration::from_millis(400), gpu));
        overlay.refresh(&STATS);
        assert_eq!(
            overlay.text,
            "5 FPS  200.0 ms  max 400.0 ms\nGPU  50.00 ms  25% of frame\n\
             VRAM 512 / 7000 MiB\nMSAA 4x\n12 draws  3456 triangles\n1024x768  Test GPU"
        );
        assert!(!overlay.add_frame(Duration::from_millis(100), None));
    }

    #[test]
    fn missing_measurements_are_reported() {
        let mut overlay = StatsOverlay::new(String::new());
        overlay.add_frame(REFRESH_INTERVAL, None);
        overlay.refresh(&RenderStats {
            memory: None,
            ..STATS
        });
        assert!(overlay.text.contains("GPU  n/a"));
        assert!(overlay.text.contains("VRAM n/a"));
    }
}
