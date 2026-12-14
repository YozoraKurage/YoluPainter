//! 頼みの絵のファイル（PNG・TGA・JPG・PSD）を読む。PSD はレイヤーを重ねた 1 枚にする（Color の流し込み先の PSD をレイヤーのまま読むのは `load`）。
//! 読んだ絵は straight RGBA8・下の行が先（文書の画素・`PixelClipboard::from_image` と同じ並び）。拡大縮小・リニアから sRGB への直しも置く。
//!
//! - 読むのは裏の仕事のスレッド（ファイルの読みと復号は重い）。取消の旗を区切りで見る。
//! - 大きさの上限: 辺 [`MAX_SIDE`]（元の絵の上限。Unity 版の画像の上限と同じ）、ファイル [`MAX_FILE_BYTES`]。超えるものは読まずに断る。
//! - 透明な画素の RGB も保つ（PNG・TGA は復号したまま。拡大縮小はアルファで重みを付け、透明な画素の RGB を混ぜない）。

use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

/// 絵の辺の上限。
pub const MAX_SIDE: u32 = 8192;
/// 絵のファイルの大きさの上限。
pub const MAX_FILE_BYTES: u64 = 512 << 20;

/// 読んだ絵（straight RGBA8、下の行が先）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 読めなかった理由（人に見せる短い文の元）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureError {
    /// ファイルを開けない・読めない。
    Io(String),
    /// 知らない形式（拡張子）。
    Format,
    /// 復号できない（壊れている）。
    Decode(String),
    /// 大きすぎる（幅・高さ）。
    TooLarge(u32, u32),
    /// PSD を取り込めない（レイヤーのままでも、平らにしても読めなかった。理由はレイヤーのままの取り込みが断った理由）。
    Psd(pigmentra_io::psd::CopyRefusal),
    Cancelled,
}

impl PictureError {
    pub fn text(&self, lang: crate::lang::Lang) -> String {
        match self {
            PictureError::Io(e) => lang.f("livelink-cannot-read-the-file", &[("e", &e)]),
            PictureError::Format => lang.t("livelink-unsupported-format").into(),
            PictureError::Decode(e) => lang.f("livelink-cannot-decode-the-picture", &[("e", &e)]),
            PictureError::TooLarge(w, h) => lang.f("livelink-too-large", &[("w", &w), ("h", &h)]),
            PictureError::Psd(why) => crate::lang::psd_copy_refusal(lang, why),
            PictureError::Cancelled => lang.t("livelink-cancelled").into(),
        }
    }
}

/// 拡張子が PSD か（大文字小文字を区別しない）。
pub fn is_psd(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("psd"))
}

/// 拡張子で形式を決めて読む。
pub fn read_picture(path: &Path, cancel: &AtomicBool) -> Result<Picture, PictureError> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let format = match ext.as_str() {
        "png" => Some(image::ImageFormat::Png),
        "tga" => Some(image::ImageFormat::Tga),
        "jpg" | "jpeg" => Some(image::ImageFormat::Jpeg),
        "psd" => None,
        _ => return Err(PictureError::Format),
    };
    let meta = std::fs::metadata(path).map_err(|e| PictureError::Io(e.to_string()))?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(PictureError::Io(if meta.is_file() {
            "too large".into()
        } else {
            "not a file".into()
        }));
    }
    let bytes = std::fs::read(path).map_err(|e| PictureError::Io(e.to_string()))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(PictureError::Cancelled);
    }
    match format {
        Some(format) => decode(&bytes, format),
        None => {
            let limits = pigmentra_io::psd::Limits {
                max_dimension: MAX_SIDE,
                max_canvas_pixels: MAX_SIDE as u64 * MAX_SIDE as u64,
                ..pigmentra_io::psd::Limits::default()
            };
            let (width, height, mut rgba) =
                pigmentra_io::psd::read_flattened(&bytes, &limits, Some(cancel)).map_err(|e| {
                    if cancel.load(Ordering::Relaxed) {
                        PictureError::Cancelled
                    } else {
                        PictureError::Decode(e.to_string())
                    }
                })?;
            flip_rows(&mut rgba, width as usize);
            Ok(Picture {
                width,
                height,
                rgba,
            })
        }
    }
}

/// PNG・TGA・JPG のバイト列を読む（上の行から読んだ絵を、下の行が先へ並べ替える）。
pub fn decode(bytes: &[u8], format: image::ImageFormat) -> Result<Picture, PictureError> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_SIDE as u64 * MAX_SIDE as u64 * 8);
    reader.limits(limits);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| PictureError::Decode(e.to_string()))?;
    if w > MAX_SIDE || h > MAX_SIDE || w == 0 || h == 0 {
        return Err(PictureError::TooLarge(w, h));
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_SIDE as u64 * MAX_SIDE as u64 * 8);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| PictureError::Decode(e.to_string()))?;
    let mut rgba = image.into_rgba8().into_raw();
    flip_rows(&mut rgba, w as usize);
    Ok(Picture {
        width: w,
        height: h,
        rgba,
    })
}

/// 行の並びを逆にする（上の行から ⇄ 下の行から）。
pub fn flip_rows(rgba: &mut [u8], width: usize) {
    let row = width * 4;
    if row == 0 {
        return;
    }
    let rows = rgba.len() / row;
    for y in 0..rows / 2 {
        let (top, bottom) = rgba.split_at_mut((rows - 1 - y) * row);
        top[y * row..(y + 1) * row].swap_with_slice(&mut bottom[..row]);
    }
}

/// 軸 1 本の、出力の位置ごとの元の画素（先頭の位置と重み）。縮めは箱の平均、広げは双線形、同じ大きさは 1 対 1。
struct Taps {
    start: usize,
    weights: Vec<f32>,
}

fn axis(source: usize, target: usize) -> Vec<Taps> {
    (0..target)
        .map(|i| {
            if source == target {
                Taps {
                    start: i,
                    weights: vec![1.0],
                }
            } else if source > target {
                let (lo, hi) = (
                    i as f64 * source as f64 / target as f64,
                    (i + 1) as f64 * source as f64 / target as f64,
                );
                let first = lo.floor() as usize;
                let last = ((hi.ceil() as usize).min(source)).max(first + 1) - 1;
                let weights = (first..=last)
                    .map(|j| {
                        let overlap = hi.min((j + 1) as f64) - lo.max(j as f64);
                        (overlap.max(0.0) / (hi - lo)) as f32
                    })
                    .collect();
                Taps {
                    start: first,
                    weights,
                }
            } else {
                let c = (i as f64 + 0.5) * source as f64 / target as f64 - 0.5;
                if c <= 0.0 {
                    Taps {
                        start: 0,
                        weights: vec![1.0],
                    }
                } else if c >= (source - 1) as f64 {
                    Taps {
                        start: source - 1,
                        weights: vec![1.0],
                    }
                } else {
                    let a = c.floor();
                    let f = (c - a) as f32;
                    Taps {
                        start: a as usize,
                        weights: vec![1.0 - f, f],
                    }
                }
            }
        })
        .collect()
}

/// straight RGBA8（下の行が先）を `to` の大きさへ拡大縮小する。アルファで重みを付けて混ぜ（透明な画素の RGB は、周りが全部透明のときだけ
/// 使う）、同じ画素しか重ならない所はその画素のまま。
pub fn resample(src: &[u8], from: [u32; 2], to: [u32; 2]) -> Vec<u8> {
    let (sw, sh) = (from[0] as usize, from[1] as usize);
    let (dw, dh) = (to[0] as usize, to[1] as usize);
    let xs = axis(sw, dw);
    let ys = axis(sh, dh);
    let mut out = vec![0u8; dw * dh * 4];
    out.par_chunks_mut(dw * 4).enumerate().for_each(|(y, row)| {
        let ty = &ys[y];
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let tx = &xs[x];
            // 1 画素しか重ならない（同じ大きさ・端）ならそのまま
            if tx.weights.len() == 1 && ty.weights.len() == 1 {
                let at = ((ty.start * sw) + tx.start) * 4;
                px.copy_from_slice(&src[at..at + 4]);
                continue;
            }
            let (mut a, mut r, mut g, mut b) = (0f32, 0f32, 0f32, 0f32);
            let (mut zw, mut zr, mut zg, mut zb) = (0f32, 0f32, 0f32, 0f32);
            let mut first: Option<[u8; 4]> = None;
            let mut same = true;
            for (j, wy) in ty.weights.iter().enumerate() {
                for (i, wx) in tx.weights.iter().enumerate() {
                    let w = wy * wx;
                    if w <= 0.0 {
                        continue;
                    }
                    let at = (((ty.start + j) * sw) + tx.start + i) * 4;
                    let p = [src[at], src[at + 1], src[at + 2], src[at + 3]];
                    match first {
                        Some(f) if f != p => same = false,
                        None => first = Some(p),
                        _ => {}
                    }
                    if p[3] == 0 {
                        zw += w;
                        zr += w * p[0] as f32;
                        zg += w * p[1] as f32;
                        zb += w * p[2] as f32;
                        continue;
                    }
                    let k = w * p[3] as f32;
                    a += k;
                    r += k * p[0] as f32;
                    g += k * p[1] as f32;
                    b += k * p[2] as f32;
                }
            }
            if same {
                px.copy_from_slice(&first.unwrap_or([0; 4]));
                continue;
            }
            let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
            let alpha = byte(a);
            if alpha == 0 {
                if zw > 0.0 {
                    px.copy_from_slice(&[byte(zr / zw), byte(zg / zw), byte(zb / zw), 0]);
                }
                continue;
            }
            px.copy_from_slice(&[byte(r / a), byte(g / a), byte(b / a), alpha]);
        }
    });
    out
}

/// リニアの RGB（A はそのまま）を sRGB の画素へ直す。
pub fn linear_to_srgb(pixels: &mut [u8]) {
    let table: Vec<u8> = (0..=255u32)
        .map(|v| {
            let c = v as f64 / 255.0;
            let s = if c <= 0.003_130_8 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (s * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect();
    for p in pixels.as_chunks_mut::<4>().0 {
        p[0] = table[p[0] as usize];
        p[1] = table[p[1] as usize];
        p[2] = table[p[2] as usize];
    }
}

/// 長い辺を `max` 以下へ縮めた絵（収まれば元のまま）。
pub fn fit_within(picture: Picture, max: u32) -> Picture {
    let long = picture.width.max(picture.height);
    if long <= max {
        return picture;
    }
    let scale = max as f64 / long as f64;
    let w = ((picture.width as f64 * scale).round() as u32).max(1);
    let h = ((picture.height as f64 * scale).round() as u32).max(1);
    Picture {
        width: w,
        height: h,
        rgba: resample(&picture.rgba, [picture.width, picture.height], [w, h]),
    }
}

