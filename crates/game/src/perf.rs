//! Frame-time probe for the 60 fps target (07). While Debug is on (F12) the
//! frame times since it was switched on are summarised in
//! `~/.ring-legends/perf.txt` every few seconds, so a play session can be
//! read against the 16.7 ms budget.

use crate::feel::user_dir;
use crate::view::View;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use std::path::Path;

/// The frame budget at 60 fps, in milliseconds.
const BUDGET_MS: f64 = 16.7;
/// Seconds between writes of the file.
const WRITE_EVERY: f32 = 5.0;
/// Frames kept, about ten minutes at 60 fps; the oldest go first.
const KEPT: usize = 36_000;

#[derive(Resource, Default)]
struct FrameLog {
    frames: Vec<f64>,
    since_write: f32,
}

pub fn plugin(app: &mut App) {
    app.add_plugins(FrameTimeDiagnosticsPlugin::default())
        .init_resource::<FrameLog>()
        .add_systems(Update, log_frames);
}

fn log_frames(
    view: Option<Res<View>>,
    store: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    mut log: ResMut<FrameLog>,
) {
    if !view.is_some_and(|v| v.debug) {
        *log = FrameLog::default();
        return;
    }
    let latest = store
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.value());
    if let Some(ms) = latest {
        if log.frames.len() == KEPT {
            log.frames.remove(0);
        }
        log.frames.push(ms);
    }
    log.since_write += time.delta_secs();
    if log.since_write >= WRITE_EVERY {
        log.since_write = 0.0;
        if let Some(dir) = user_dir() {
            let _ = write_report(&dir, &report(&log.frames));
        }
    }
}

/// The value at fraction `p` of the sorted `frames`.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

/// The text of the file: frame count, p50, p99 and max in milliseconds, and
/// whether p99 holds the 60 fps budget.
fn report(frames: &[f64]) -> String {
    if frames.is_empty() {
        return "frames 0\n".to_string();
    }
    let mut sorted = frames.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p99 = percentile(&sorted, 0.99);
    format!(
        "frames {}\np50 {:.1} ms\np99 {:.1} ms\nmax {:.1} ms\nbudget p99 < {BUDGET_MS} ms: {}\n",
        sorted.len(),
        percentile(&sorted, 0.50),
        p99,
        sorted[sorted.len() - 1],
        if p99 < BUDGET_MS { "PASS" } else { "FAIL" },
    )
}

fn write_report(dir: &Path, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("perf.txt"), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_the_percentiles_and_the_verdict() {
        let mut frames = vec![8.0; 99];
        frames.push(30.0);
        let text = report(&frames);
        assert!(text.contains("frames 100\n"));
        assert!(text.contains("p50 8.0 ms"));
        assert!(text.contains("p99 8.0 ms"));
        assert!(text.contains("max 30.0 ms"));
        assert!(text.contains("PASS"));
        let slow = report(&[20.0; 10]);
        assert!(slow.contains("FAIL"));
        assert_eq!(report(&[]), "frames 0\n");
    }

    #[test]
    fn the_writer_makes_the_folder_and_replaces_the_file() {
        let dir = std::env::temp_dir().join(format!("rl-perf-{}", std::process::id()));
        write_report(&dir, "one\n").unwrap();
        write_report(&dir, "two\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("perf.txt")).unwrap(),
            "two\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
