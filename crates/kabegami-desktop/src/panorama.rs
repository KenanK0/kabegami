//! One picture across every screen, cut into one piece per screen, for systems that cannot span a
//! wallpaper themselves (macOS).

use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbImage};

/// A screen's place on the desktop, in the desktop's own units (points), and its real pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub pixels: (u32, u32),
}

/// Covers the rectangle around all the screens with `image` (centred, the overflow cropped), and
/// cuts each screen's piece at its own resolution.
pub fn cut(image: &DynamicImage, screens: &[Place]) -> Vec<RgbImage> {
    let left = screens.iter().map(|s| s.x).fold(f64::INFINITY, f64::min);
    let top = screens.iter().map(|s| s.y).fold(f64::INFINITY, f64::min);
    let right = screens
        .iter()
        .map(|s| s.x + s.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = screens
        .iter()
        .map(|s| s.y + s.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let (wide, high) = ((right - left).max(1.0), (bottom - top).max(1.0));

    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    // Picture pixels per desktop unit, and where the desktop's corner falls on the picture.
    let scale = f64::min(w / wide, h / high);
    let (from_x, from_y) = ((w - wide * scale) / 2.0, (h - high * scale) / 2.0);

    let source = image.to_rgb8();
    screens
        .iter()
        .map(|s| {
            let x = (from_x + (s.x - left) * scale).round().max(0.0) as u32;
            let y = (from_y + (s.y - top) * scale).round().max(0.0) as u32;
            let x = x.min(image.width().saturating_sub(1));
            let y = y.min(image.height().saturating_sub(1));
            let width = ((s.width * scale).round() as u32).clamp(1, image.width() - x);
            let height = ((s.height * scale).round() as u32).clamp(1, image.height() - y);
            let piece = imageops::crop_imm(&source, x, y, width, height).to_image();
            let (pixels_w, pixels_h) = (s.pixels.0.max(1), s.pixels.1.max(1));
            imageops::resize(&piece, pixels_w, pixels_h, FilterType::CatmullRom)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Place {
        Place {
            x,
            y,
            width,
            height,
            pixels: ((width * scale) as u32, (height * scale) as u32),
        }
    }

    /// Red on the left half, blue on the right one.
    fn two_halves(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, _| {
            image::Rgb(if x < width / 2 {
                [255, 0, 0]
            } else {
                [0, 0, 255]
            })
        }))
    }

    #[test]
    fn each_screen_gets_its_own_part_at_its_own_resolution() {
        let screens = [
            screen(0.0, 0.0, 100.0, 50.0, 2.0),
            screen(100.0, 0.0, 100.0, 50.0, 1.0),
        ];
        let pieces = cut(&two_halves(400, 100), &screens);
        assert_eq!(pieces[0].dimensions(), (200, 100));
        assert_eq!(pieces[1].dimensions(), (100, 50));
        assert_eq!(pieces[0].get_pixel(100, 50).0, [255, 0, 0]);
        assert_eq!(pieces[1].get_pixel(50, 25).0, [0, 0, 255]);
    }

    #[test]
    fn screens_left_of_and_above_the_main_one_have_negative_places() {
        let screens = [
            screen(0.0, 0.0, 100.0, 100.0, 1.0),
            screen(-100.0, -20.0, 100.0, 100.0, 1.0),
        ];
        let pieces = cut(&two_halves(1000, 600), &screens);
        assert_eq!(pieces[0].get_pixel(50, 50).0, [0, 0, 255]);
        assert_eq!(pieces[1].get_pixel(50, 50).0, [255, 0, 0]);
    }

    #[test]
    fn a_tiny_picture_does_not_crash() {
        let screens = [
            screen(0.0, 0.0, 1920.0, 1080.0, 0.01),
            screen(1920.0, 0.0, 1920.0, 1080.0, 0.01),
        ];
        assert_eq!(cut(&two_halves(1, 1), &screens).len(), 2);
    }
}
