//! 取り込んだ筆先・質感の画像のファイル（設定のフォルダの `brushes/images/<SHA-256>.png`）。
//!
//! 画像は名前・大きさ・画素の SHA-256 で名づける（内容が同じなら同じファイル。ABR のプリセットが同じ筆先を共有しても 1 枚しか
//! 置かず、同じファイルを取り込み直しても増えない）。形は 8 bit の灰色の PNG で、値は 255 − 覆い（暗いほど塗る。Krita・GIMP の
//! 筆先の約束と同じなので、ほかのアプリでもそのまま開ける）、行は上から。名前は PNG の `Title`（iTXt, UTF-8）に持つ。
//! 読むときは名前と画素から指紋を取り直してファイル名と突き合わせるので、壊れたファイル・名前だけ付け替えたファイルは
//! 別の画像として通らない。

use std::io::Cursor;

use pigmentra_core::BrushTip;
use sha2::{Digest, Sha256};

use super::store::StoreError;

/// 画像 1 ファイルの大きさの上限（2048 × 2048 の灰色の PNG が収まる）。
pub const MAX_IMAGE_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// PNG を展開して持ってよい大きさの上限。
const MAX_DECODED_BYTES: usize = 8 * 1024 * 1024;
/// 名前の長さの上限（バイト）。
const MAX_NAME_BYTES: usize = 4096;
const TITLE: &str = "Title";

/// 内容の SHA-256（小文字の 16 進 64 文字）。ファイル名になる。名前も含める（名前が違えば別の画像）。
pub fn fingerprint(tip: &BrushTip) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"pigmentra-tip 1\0");
    hasher.update(tip.name().as_bytes());
    hasher.update([0u8]);
    hasher.update(tip.width().to_le_bytes());
    hasher.update(tip.height().to_le_bytes());
    hasher.update(tip.alpha());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 指紋の形（小文字の 16 進 64 文字）か。ファイル名に使うので、パスの区切りなどが紛れ込まないことをここで保つ。
pub fn is_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// 画像を PNG にする。
pub fn encode(tip: &BrushTip) -> Result<Vec<u8>, StoreError> {
    let (w, h) = (tip.width() as usize, tip.height() as usize);
    // 筆先の行は下から、PNG の行は上から。値は 255 − 覆い
    let mut gray = vec![0u8; w * h];
    for y in 0..h {
        let from = &tip.alpha()[(h - 1 - y) * w..(h - y) * w];
        for (x, a) in from.iter().enumerate() {
            gray[y * w + x] = 255 - a;
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, tip.width(), tip.height());
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .add_itxt_chunk(TITLE.into(), tip.name().into())
        .map_err(|_| StoreError::BadImage(String::new()))?;
    let mut writer = encoder
        .write_header()
        .map_err(|_| StoreError::BadImage(String::new()))?;
    writer
        .write_image_data(&gray)
        .map_err(|_| StoreError::BadImage(String::new()))?;
    writer
        .finish()
        .map_err(|_| StoreError::BadImage(String::new()))?;
    Ok(out)
}

/// PNG から画像を読む。この形（8 bit の灰色・上限以内の大きさ）でなければ断る。
pub fn decode(bytes: &[u8]) -> Result<BrushTip, StoreError> {
    let bad = || StoreError::BadImage(String::new());
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: MAX_DECODED_BYTES,
    });
    let mut reader = decoder.read_info().map_err(|_| bad())?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.color_type != png::ColorType::Grayscale
        || info.bit_depth != png::BitDepth::Eight
        || width < 1
        || height < 1
        || width > BrushTip::MAX_SIZE
        || height > BrushTip::MAX_SIZE
    {
        return Err(bad());
    }
    let name = match info.utf8_text.iter().find(|c| c.keyword == TITLE) {
        Some(chunk) => chunk.get_text().map_err(|_| bad())?,
        None => String::new(),
    };
    if name.len() > MAX_NAME_BYTES {
        return Err(bad());
    }
    let size = reader.output_buffer_size().ok_or_else(bad)?;
    if size != width as usize * height as usize {
        return Err(bad());
    }
    let mut gray = vec![0u8; size];
    reader.next_frame(&mut gray).map_err(|_| bad())?;
    let (w, h) = (width as usize, height as usize);
    let mut alpha = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            alpha[(h - 1 - y) * w + x] = 255 - gray[y * w + x];
        }
    }
    BrushTip::new(&name, width, height, alpha).map_err(|_| bad())
}

