//! Small copies of the wallpapers for the interface, and the colours it borrows from them
//! ("Chameleon": the interface takes the colours of the wallpaper on screen).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, RgbImage};
use serde::{Deserialize, Serialize};

/// Width of a thumbnail, in pixels.
pub const THUMB_WIDTH: u32 = 480;

/// A bin must cover this share of the picture for its colour to count as "vivid".
const VIVID_MIN_SHARE: f32 = 0.015;
/// Below this chroma (OKLab), the picture has no vivid colour: the dominant one stands in.
const VIVID_MIN_CHROMA: f32 = 0.05;
/// Above this mean lightness (OKLab), the picture counts as light.
const LIGHT_ABOVE: f32 = 0.66;

/// The colours of a picture, as CSS `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swatch {
    /// The colour covering most of the picture.
    pub dominant: String,
    /// Its most vivid colour that still covers a real part of it.
    pub vivid: String,
    /// The picture is light overall, so the interface goes light too.
    pub light: bool,
}

/// Writes a JPEG thumbnail of `source` to `dest`, [`THUMB_WIDTH`] wide, and returns its colours.
pub fn make(source: &Path, dest: &Path) -> Result<Swatch, String> {
    let image = ImageReader::open(source)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("{}: {e}", source.display()))?
        .decode()
        .map_err(|e| format!("{}: {e}", source.display()))?;
    let height = (u64::from(image.height()) * u64::from(THUMB_WIDTH)
        / u64::from(image.width().max(1)))
    .max(1) as u32;
    let thumb = image.thumbnail(THUMB_WIDTH, height).to_rgb8();

    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let part = dest.with_extension("part");
    let write = || -> Result<(), String> {
        let file = File::create(&part).map_err(|e| e.to_string())?;
        JpegEncoder::new_with_quality(BufWriter::new(file), 85)
            .encode_image(&thumb)
            .map_err(|e| e.to_string())
    };
    if let Err(err) = write() {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{}: {err}", dest.display()));
    }
    std::fs::rename(&part, dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(swatch(&thumb))
}

/// The colours of a picture: colours are grouped in coarse bins (8 levels per channel); the
/// fullest bin gives the dominant colour, and the most saturated bin that still covers a real
/// part of the picture gives the vivid one.
pub fn swatch(image: &RgbImage) -> Swatch {
    let small = DynamicImage::ImageRgb8(image.clone())
        .resize_exact(64, 36, FilterType::Triangle)
        .to_rgb8();
    let mut bins = vec![(0u32, [0u32; 3]); 512];
    let mut lightness = 0.0;
    for pixel in small.pixels() {
        let [r, g, b] = pixel.0;
        let bin = &mut bins
            [(usize::from(r >> 5) << 6) | (usize::from(g >> 5) << 3) | usize::from(b >> 5)];
        bin.0 += 1;
        bin.1[0] += u32::from(r);
        bin.1[1] += u32::from(g);
        bin.1[2] += u32::from(b);
        lightness += oklab([r, g, b])[0];
    }
    let total = small.pixels().len() as f32;
    let mean = |(count, sum): &(u32, [u32; 3])| sum.map(|s| (s / count.max(&1)) as u8);

    let dominant = mean(
        bins.iter()
            .max_by_key(|(count, _)| *count)
            .expect("512 bins"),
    );
    let vivid = bins
        .iter()
        .filter(|(count, _)| *count as f32 >= total * VIVID_MIN_SHARE)
        .map(|bin| {
            let rgb = mean(bin);
            let [_, a, b] = oklab(rgb);
            (rgb, a.hypot(b))
        })
        .filter(|(_, chroma)| *chroma >= VIVID_MIN_CHROMA)
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map_or(dominant, |(rgb, _)| rgb);

    Swatch {
        dominant: hex(dominant),
        vivid: hex(vivid),
        light: lightness / total > LIGHT_ABOVE,
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// sRGB to OKLab (Björn Ottosson's matrices): `[L, a, b]`, L from 0 to 1.
fn oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
