//! The app's icon, from `assets/icon.png`. The window icon covers Windows
//! and Linux; winit ignores it on macOS, so there the Dock icon is set
//! through AppKit instead (a bare binary has no bundle to take one from).

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, set_icon);
}

/// The icon's size and RGBA pixels.
#[cfg(any(test, not(target_os = "macos")))]
fn decode(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    pixels.truncate(info.buffer_size());
    Some((info.width, info.height, pixels))
}

#[cfg(target_os = "macos")]
fn set_icon(_main_thread: NonSendMarker, mut done: Local<bool>) {
    if std::mem::replace(&mut *done, true) {
        return;
    }
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON_PNG);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        warn!("The app icon is not a picture AppKit reads");
        return;
    };
    // SAFETY: on the main thread, with a valid image.
    unsafe { NSApplication::sharedApplication(main_thread).setApplicationIconImage(Some(&image)) };
}

#[cfg(not(target_os = "macos"))]
fn set_icon(
    _main_thread: NonSendMarker,
    windows: Query<Entity, With<Window>>,
    mut done: Local<bool>,
) {
    if *done || windows.is_empty() {
        return;
    }
    *done = true;
    let Some((width, height, rgba)) = decode(ICON_PNG) else {
        warn!("The app icon does not decode");
        return;
    };
    let Ok(icon) = winit::window::Icon::from_rgba(rgba, width, height) else {
        warn!("The app icon does not fit a window icon");
        return;
    };
    bevy::winit::WINIT_WINDOWS.with_borrow(|winit_windows| {
        for entity in &windows {
            if let Some(window) = winit_windows.get_window(entity) {
                window.set_window_icon(Some(icon.clone()));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_decodes_to_a_square_rgba_picture() {
        let (width, height, rgba) = decode(ICON_PNG).expect("icon decodes");
        assert_eq!((width, height), (512, 512));
        assert_eq!(rgba.len(), 512 * 512 * 4);
    }

    #[test]
    fn icon_has_clear_corners_and_a_solid_middle() {
        let (width, _, rgba) = decode(ICON_PNG).unwrap();
        let alpha = |x: usize, y: usize| rgba[(y * width as usize + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(256, 256), 255);
    }
}
