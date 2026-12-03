//! Kabegami's own transition between two wallpapers, "develop": the new picture comes up like a
//! photograph in the developer bath. Its darkest tones appear first, then the mid-tones, then the
//! highlights, in soft patches that follow the shapes of the picture.
//!
//! This is the pixel work only, the same on every system. Each platform puts the frames on the
//! desktop its own way.

use std::path::Path;

use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageReader, RgbaImage};

/// Width of the soft front between the tones already developed and the ones still to come, on
/// the 0–1 tone scale. Wider is softer.
const SOFTNESS: f32 = 0.4;
/// How much the fine detail shapes the front, next to the broad, blurred tones.
const DETAIL: f32 = 0.15;
/// The broad tones are worked out on a picture this many times smaller, then blurred.
const BROAD_SCALE: u32 = 12;
const BROAD_BLUR: f32 = 2.5;

/// One screen's transition, ready to play: the picture it shows now and the one it moves to,
/// both scaled the way the system shows them ("fill").
pub struct Develop {
    width: u32,
    height: u32,
    /// BGRA, rows top to bottom: what a Windows DIB wants.
    from: Vec<u8>,
    to: Vec<u8>,
    /// When each pixel develops: 0 first, 255 last.
    order: Vec<u8>,
}

impl Develop {
    /// From the files on disk. Fails if either cannot be read as a picture.
    pub fn open(from: &Path, to: &Path, width: u32, height: u32) -> Result<Self, String> {
        let read = |path: &Path| -> Result<DynamicImage, String> {
            ImageReader::open(path)
                .and_then(|r| r.with_guessed_format())
                .map_err(|e| format!("{}: {e}", path.display()))?
                .decode()
                .map_err(|e| format!("{}: {e}", path.display()))
        };
        Ok(Self::new(&read(from)?, &read(to)?, width, height))
    }

    pub fn new(from: &DynamicImage, to: &DynamicImage, width: u32, height: u32) -> Self {
        let from = fill(from, width, height);
        let to = fill(to, width, height);
        let order = develop_order(&to);
        Self {
            width,
            height,
            from: bgra(from),
            to: bgra(to),
            order,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Writes the frame at `progress` (0: the old picture, 1: the new one) into `out`, which
    /// holds `width × height` BGRA pixels.
    pub fn frame(&self, progress: f32, out: &mut [u8]) {
        let weights = weights(progress);
        let pixels = out
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.from.as_chunks::<4>().0)
            .zip(self.to.as_chunks::<4>().0)
            .zip(&self.order);
        for (((out, from), to), &order) in pixels {
            let weight = i32::from(weights[usize::from(order)]);
            for c in 0..3 {
                let (a, b) = (i32::from(from[c]), i32::from(to[c]));
                out[c] = (a + (((b - a) * weight) >> 8)) as u8;
            }
            out[3] = 255;
        }
    }
}

/// Scales `image` the way "fill" shows it: covering the whole `width × height` screen, centred,
/// the overflow cropped.
pub fn fill(image: &DynamicImage, width: u32, height: u32) -> RgbaImage {
    let (w, h) = (image.width().max(1), image.height().max(1));
    let scale = f64::max(
        f64::from(width) / f64::from(w),
        f64::from(height) / f64::from(h),
    );
    let scaled_w = ((f64::from(w) * scale).round() as u32).max(width);
    let scaled_h = ((f64::from(h) * scale).round() as u32).max(height);
    let scaled = imageops::resize(
        &image.to_rgba8(),
        scaled_w,
        scaled_h,
        FilterType::CatmullRom,
    );
    let (x, y) = ((scaled_w - width) / 2, (scaled_h - height) / 2);
    imageops::crop_imm(&scaled, x, y, width, height).to_image()
}

fn bgra(image: RgbaImage) -> Vec<u8> {
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    pixels
}

/// When each pixel of the new picture develops: mostly by its broad, blurred tone (so whole
/// shapes come up together), a little by its own detail. Stretched so that a dark picture uses
/// the whole transition too.
fn develop_order(to: &RgbaImage) -> Vec<u8> {
    let (width, height) = to.dimensions();
    let fine = GrayImage::from_fn(width, height, |x, y| {
        let p = to.get_pixel(x, y).0;
        let luma = 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        image::Luma([luma.round() as u8])
    });
    let small = imageops::resize(
        &fine,
        (width / BROAD_SCALE).max(1),
        (height / BROAD_SCALE).max(1),
        FilterType::Triangle,
    );
    let broad = imageops::resize(
        &imageops::blur(&small, BROAD_BLUR),
        width,
        height,
        FilterType::Triangle,
    );
    let mixed: Vec<f32> = broad
        .as_raw()
        .iter()
        .zip(fine.as_raw())
        .map(|(&b, &f)| (1.0 - DETAIL) * f32::from(b) + DETAIL * f32::from(f))
        .collect();
    let (low, high) = mixed
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let span = (high - low).max(1.0);
    mixed
        .iter()
        .map(|&v| ((v - low) / span * 255.0).round() as u8)
        .collect()
}

/// For each development order (0–255), how much of the new picture shows at `progress`, from 0
/// to 256. The front eases in and out, and each pixel turns over smoothly.
fn weights(progress: f32) -> [u16; 256] {
    let p = progress.clamp(0.0, 1.0);
    let eased = p * p * (3.0 - 2.0 * p);
    let front = eased * (1.0 + SOFTNESS);
    let mut weights = [0u16; 256];
    for (order, weight) in weights.iter_mut().enumerate() {
        let x = ((front - order as f32 / 255.0) / SOFTNESS).clamp(0.0, 1.0);
        *weight = (x * x * (3.0 - 2.0 * x) * 256.0).round() as u16;
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(width, height, Rgba(rgba)))
    }

    #[test]
    fn fill_covers_the_screen_and_crops_the_sides_evenly() {
        // Three vertical bands: red, green, blue. A square screen keeps the middle one.
        let bands = RgbaImage::from_fn(300, 100, |x, _| match x / 100 {
            0 => Rgba([255, 0, 0, 255]),
            1 => Rgba([0, 255, 0, 255]),
            _ => Rgba([0, 0, 255, 255]),
        });
        let filled = fill(&DynamicImage::ImageRgba8(bands), 50, 50);
        assert_eq!(filled.dimensions(), (50, 50));
        assert_eq!(filled.get_pixel(25, 25).0, [0, 255, 0, 255]);
        assert_eq!(filled.get_pixel(2, 2).0, [0, 255, 0, 255]);
    }

    #[test]
    fn fill_enlarges_a_small_picture() {
        let filled = fill(&solid(10, 5, [9, 9, 9, 255]), 64, 36);
        assert_eq!(filled.dimensions(), (64, 36));
    }

    #[test]
    fn the_first_frame_is_the_old_picture_and_the_last_the_new_one() {
        let develop = Develop::new(
            &solid(32, 18, [10, 20, 30, 255]),
            &solid(32, 18, [200, 150, 100, 255]),
            16,
            9,
        );
        let mut frame = vec![0u8; 16 * 9 * 4];

        develop.frame(0.0, &mut frame);
        assert!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [30, 20, 10, 255]),
            "BGRA of the old picture"
        );
        develop.frame(1.0, &mut frame);
        assert!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [100, 150, 200, 255]),
            "BGRA of the new picture"
        );
    }

    #[test]
    fn dark_tones_develop_before_light_ones() {
        // The new picture: dark on the left half, light on the right half.
        let halves = RgbaImage::from_fn(200, 100, |x, _| {
            if x < 100 {
                Rgba([20, 20, 20, 255])
            } else {
                Rgba([235, 235, 235, 255])
            }
        });
        let develop = Develop::new(
            &solid(200, 100, [128, 0, 0, 255]),
            &DynamicImage::ImageRgba8(halves),
            200,
            100,
        );
        let mut frame = vec![0u8; 200 * 100 * 4];
        develop.frame(0.45, &mut frame);

        // How far each side moved away from the old picture's red (BGRA: red is index 2).
        let red_left = frame[(50 * 200 + 10) * 4 + 2];
        let red_right = frame[(50 * 200 + 190) * 4 + 2];
        let moved_left = 128i32 - i32::from(red_left);
        let moved_right = i32::from(red_right) - 128;
        assert!(
            moved_left > 60,
            "the dark side is well on its way ({red_left})"
        );
        assert!(
            moved_right < 30,
            "the light side has barely started ({red_right})"
        );
    }

    #[test]
    fn every_pixel_only_moves_forward() {
        let mut previous = weights(0.0);
        for step in 1..=50 {
            let current = weights(step as f32 / 50.0);
            assert!(current.iter().zip(&previous).all(|(c, p)| c >= p));
            previous = current;
        }
        assert!(previous.iter().all(|&w| w == 256));
        assert!(weights(0.0).iter().all(|&w| w == 0));
    }
}
