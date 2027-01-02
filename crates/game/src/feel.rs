//! How the camera feels: the zoom step and the trackpad speed. Kept in one
//! small file for the player, not in a world or a save.

use std::path::{Path, PathBuf};

const FILE: &str = "feel.txt";

/// Zoom steps offered, in percent a notch.
pub const ZOOM_STEPS: [u32; 7] = [2, 5, 10, 15, 20, 30, 50];

/// Trackpad speeds offered, in pixels of scroll a notch. More pixels is
/// slower.
pub const TRACKPAD_PIXELS: [u32; 7] = [10, 20, 40, 80, 120, 200, 400];

/// UI sizes offered, in percent.
pub const UI_SCALES: [u32; 3] = [100, 125, 150];

/// Name tag modes offered: selected only, all, off.
pub const NAME_TAGS: [u32; 3] = [0, 1, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feel {
    pub zoom_step: u32,
    pub trackpad_pixels: u32,
    pub ui_scale: u32,
    /// Which name tags show on the map: 0 selected, 1 all, 2 off.
    pub name_tags: u32,
    /// Whether dig and build plans on other levels show on the viewed one:
    /// 0 off, 1 on.
    pub other_plans: u32,
    /// Whether blood on the ground shows: 0 off, 1 on.
    pub blood: u32,
    /// Whether the Debug panel's tab shows: 0 off, 1 on.
    pub debug_panel: u32,
}

impl Default for Feel {
    fn default() -> Feel {
        Feel {
            zoom_step: 5,
            trackpad_pixels: 40,
            ui_scale: 100,
            name_tags: 0,
            other_plans: 0,
            blood: 1,
            debug_panel: 0,
        }
    }
}

/// The entry before `now` in `list`, wrapping; the last if `now` is not in it.
fn prev_in(list: &[u32], now: u32) -> u32 {
    match list.iter().position(|&v| v == now) {
        Some(i) => list[(i + list.len() - 1) % list.len()],
        None => list[list.len() - 1],
    }
}

/// The entry after `now` in `list`, wrapping; the first if `now` is not in it.
fn next_in(list: &[u32], now: u32) -> u32 {
    match list.iter().position(|&v| v == now) {
        Some(i) => list[(i + 1) % list.len()],
        None => list[0],
    }
}

impl Feel {
    /// What one notch multiplies the zoom by.
    pub fn step_factor(&self) -> f32 {
        1.0 + self.zoom_step as f32 / 100.0
    }

    pub fn next_zoom_step(&mut self) {
        self.zoom_step = next_in(&ZOOM_STEPS, self.zoom_step);
    }

    pub fn next_trackpad(&mut self) {
        self.trackpad_pixels = next_in(&TRACKPAD_PIXELS, self.trackpad_pixels);
    }

    pub fn next_ui_scale(&mut self) {
        self.ui_scale = next_in(&UI_SCALES, self.ui_scale);
    }

    pub fn prev_zoom_step(&mut self) {
        self.zoom_step = prev_in(&ZOOM_STEPS, self.zoom_step);
    }

    pub fn prev_trackpad(&mut self) {
        self.trackpad_pixels = prev_in(&TRACKPAD_PIXELS, self.trackpad_pixels);
    }

    pub fn prev_ui_scale(&mut self) {
        self.ui_scale = prev_in(&UI_SCALES, self.ui_scale);
    }

    pub fn next_name_tags(&mut self) {
        self.name_tags = next_in(&NAME_TAGS, self.name_tags);
    }

    pub fn toggle_other_plans(&mut self) {
        self.other_plans = 1 - self.other_plans.min(1);
    }

    pub fn toggle_blood(&mut self) {
        self.blood = 1 - self.blood.min(1);
    }

    /// What every UI size is multiplied by.
    pub fn ui_factor(&self) -> f32 {
        self.ui_scale as f32 / 100.0
    }

    pub fn to_text(self) -> String {
        format!(
            "zoom_step {}\ntrackpad_pixels {}\nui_scale {}\nname_tags {}\nother_plans {}\nblood {}\ndebug_panel {}\n",
            self.zoom_step,
            self.trackpad_pixels,
            self.ui_scale,
            self.name_tags,
            self.other_plans,
            self.blood,
            self.debug_panel
        )
    }

    /// Reads values from the lines it knows; a value out of range keeps the
    /// default.
    pub fn from_text(text: &str) -> Feel {
        let mut out = Feel::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once(' ') else {
                continue;
            };
            let Ok(value) = value.trim().parse::<u32>() else {
                continue;
            };
            match name {
                "zoom_step" if (1..=100).contains(&value) => out.zoom_step = value,
                "trackpad_pixels" if (1..=2000).contains(&value) => {
                    out.trackpad_pixels = value;
                }
                "ui_scale" if UI_SCALES.contains(&value) => out.ui_scale = value,
                "name_tags" if NAME_TAGS.contains(&value) => out.name_tags = value,
                "other_plans" if value <= 1 => out.other_plans = value,
                "blood" if value <= 1 => out.blood = value,
                "debug_panel" if value <= 1 => out.debug_panel = value,
                _ => {}
            }
        }
        out
    }

    pub fn load(dir: &Path) -> Feel {
        std::fs::read_to_string(dir.join(FILE))
            .map_or_else(|_| Feel::default(), |t| Feel::from_text(&t))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(FILE), self.to_text())
    }
}

/// The player's settings folder.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".ring-legends"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_step_is_five_percent_and_the_trackpad_forty_pixels() {
        let f = Feel::default();
        assert_eq!((f.zoom_step, f.trackpad_pixels), (5, 40));
        assert!((f.step_factor() - 1.05).abs() < 1e-6);
    }

    #[test]
    fn each_setting_cycles_through_its_list_and_wraps() {
        let mut f = Feel::default();
        for _ in 0..ZOOM_STEPS.len() {
            f.next_zoom_step();
        }
        assert_eq!(f.zoom_step, 5);
        f.next_zoom_step();
        assert_eq!(f.zoom_step, 10);
        for _ in 0..TRACKPAD_PIXELS.len() {
            f.next_trackpad();
        }
        assert_eq!(f.trackpad_pixels, 40);
        f.next_trackpad();
        assert_eq!(f.trackpad_pixels, 80);
        f.zoom_step = 7;
        f.next_zoom_step();
        assert_eq!(f.zoom_step, 2, "an odd value goes to the first");
    }

    #[test]
    fn plans_on_other_levels_are_off_until_turned_on() {
        let mut f = Feel::default();
        assert_eq!(f.other_plans, 0);
        f.toggle_other_plans();
        assert_eq!(f.other_plans, 1);
        f.toggle_other_plans();
        assert_eq!(f.other_plans, 0);
        assert_eq!(Feel::from_text("other_plans 2\n").other_plans, 0);
    }

    #[test]
    fn blood_shows_until_turned_off() {
        let mut f = Feel::default();
        assert_eq!(f.blood, 1);
        f.toggle_blood();
        assert_eq!(f.blood, 0);
        assert_eq!(Feel::from_text(&f.to_text()).blood, 0);
        f.toggle_blood();
        assert_eq!(f.blood, 1);
        assert_eq!(Feel::from_text("zoom_step 5\n").blood, 1, "an old file");
    }

    #[test]
    fn settings_round_trip_through_a_file_and_bad_values_keep_defaults() {
        let dir = std::env::temp_dir().join(format!("rl-feel-{}", std::process::id()));
        assert_eq!(Feel::load(&dir), Feel::default());
        let f = Feel {
            zoom_step: 15,
            trackpad_pixels: 120,
            ui_scale: 150,
            name_tags: 2,
            other_plans: 1,
            blood: 0,
            debug_panel: 1,
        };
        f.save(&dir).unwrap();
        assert_eq!(Feel::load(&dir), f);
        let _ = std::fs::remove_dir_all(&dir);
        let bad = Feel::from_text("zoom_step 0\ntrackpad_pixels abc\nzoom_step\nui_scale 130\n");
        assert_eq!(bad, Feel::default());
    }
}
