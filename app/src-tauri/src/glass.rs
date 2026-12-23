//! The Windows sidebar's glass: a soft blur of the desktop wallpaper, as Windows 11 uses in its
//! own Settings. Windows' real glass fills the whole window rectangle, so it would show outside
//! the window's rounded corners. The picture is read and blurred here and only shown in the window.

use image::{DynamicImage, Rgb, RgbImage};
use serde_json::{json, Value};

/// Text on the sidebar stays readable over any wallpaper: the dark picture is never brighter
/// than this, the light one never darker.
const DARK_MAX: f32 = 100.0;
const DARK_MIN: f32 = 24.0; // and a black one still reads as a panel, not a hole
const LIGHT_MIN: f32 = 190.0;

fn luma(p: &Rgb<u8>) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

/// A small blurred copy for dark mode and one for light mode.
fn soften(picture: &DynamicImage) -> (RgbImage, RgbImage) {
    let small = picture.thumbnail(160, 160).blur(5.0).to_rgb8();
    let (min, max) = small.pixels().map(luma).fold((255.0f32, 1.0f32), |(a, b), l| (a.min(l), b.max(l)));
    let down = ((DARK_MAX - DARK_MIN) / max).min(1.0);
    let up = ((255.0 - LIGHT_MIN) / (255.0 - min).max(1.0)).min(1.0);
    let map = |f: &dyn Fn(f32) -> f32| {
        let mut out = small.clone();
        out.pixels_mut().for_each(|p| p.0.iter_mut().for_each(|c| *c = f(*c as f32).round() as u8));
        out
    };
    (map(&|c| (DARK_MIN + c * down).min(255.0)), map(&|c| 255.0 - (255.0 - c) * up))
}

/// {key, width, height, dark, light} with the pictures as base64 PNGs; {key} alone when the
/// wallpaper is still the one named by `known`; null when there is no glass to show (no
/// wallpaper, or transparency effects turned off in Windows).
pub fn wallpaper(known: &str) -> Value {
    let Some(file) = wallpaper_file() else { return Value::Null };
    let Ok(meta) = std::fs::metadata(&file) else { return Value::Null };
    let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    let key = format!("{time}-{}", meta.len());
    if key == known {
        return json!({"key": key});
    }
    let Ok(bytes) = std::fs::read(&file) else { return Value::Null };
    let Ok(picture) = image::load_from_memory(&bytes) else { return Value::Null };
    let (dark, light) = soften(&picture);
    json!({"key": key, "width": picture.width(), "height": picture.height(), "dark": png(dark), "light": png(light)})
}

fn png(picture: RgbImage) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = DynamicImage::from(picture).write_to(&mut out, image::ImageFormat::Png);
    STANDARD.encode(out.into_inner())
}

/// The copy of the wallpaper Windows itself shows, which also follows slideshows and Spotlight.
#[cfg(windows)]
fn wallpaper_file() -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(test) = std::env::var_os("CVB_WALLPAPER") {
        return Some(test.into()); // development: try the glass without changing the desktop
    }
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut on, mut size) = (1u32, 4u32);
    let mut path = [0u16; 1024];
    // SAFETY: every buffer outlives its call and is passed with its true size.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("EnableTransparency").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut on as *mut u32).cast(),
            &mut size,
        );
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, path.as_mut_ptr().cast(), 0);
    }
    if on == 0 || path[0] == 0 {
        return None; // turned off, or a plain colour instead of a picture
    }
    let shown = dirs::config_dir()?.join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    let named = std::path::PathBuf::from(String::from_utf16_lossy(&path).trim_end_matches('\0'));
    [shown, named].into_iter().find(|p| p.is_file())
}

/// A Mac has its own glass (tauri.macos.conf.json).
#[cfg(not(windows))]
fn wallpaper_file() -> Option<std::path::PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_readable_over_any_wallpaper() {
        // Half white, half black: the hardest picture for both modes.
        let picture = DynamicImage::from(RgbImage::from_fn(800, 450, |x, _| if x < 400 { Rgb([255; 3]) } else { Rgb([0; 3]) }));
        let (dark, light) = soften(&picture);
        assert!(dark.width() <= 160 && dark.height() <= 160);
        assert!(dark.pixels().all(|p| luma(p) <= DARK_MAX + 1.0));
        assert!(dark.pixels().all(|p| luma(p) >= DARK_MIN - 1.0));
        assert!(light.pixels().all(|p| luma(p) >= LIGHT_MIN - 1.0));
    }
}
