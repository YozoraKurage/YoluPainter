//! ライブラリの PNG を読む。寸法はヘッダーで先に見て、大きすぎる画像は画素を展開する前に断る。
//!
//! 読むと straight RGBA8 になる。パレット・グレー・インターレース・1〜4 ビットの PNG は、画素の値を変えずに 8 ビットの RGBA へ
//! 広げるだけ。16 ビットの PNG だけは値が丸められる（`rounds_to_8_bit`。使うときに知らせる）。ICC・ガンマ（iCCP・gAMA）は使わず、
//! 保存された値が画像そのもの（Unity 版の `RgbaPng` と同じ。Unity 版は、自分の読み方に当てはまらない PNG を Unity の復号器で読み、
//! 「Unity が復号した」と知らせる）。
use image::ImageDecoder;

/// 取り込める画像の 1 辺の上限（棚の画像・core の画像の入力と同じ）。
pub const MAX_SIDE: u32 = 8192;

/// 読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// PNG として読めない（壊れている・PNG でない）。
    Unreadable,
    /// 1 辺が 1〜8192 の外。
    Size,
}

fn decoder(
    bytes: &[u8],
) -> Result<image::codecs::png::PngDecoder<std::io::Cursor<&[u8]>>, Problem> {
    image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes))
        .map_err(|_| Problem::Unreadable)
}

/// PNG のヘッダー（IHDR）の、1 画素の 1 色あたりのビット数が 16 か（読むと 8 ビットへ丸められる）。ヘッダーが読めなければ false。
pub fn rounds_to_8_bit(bytes: &[u8]) -> bool {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.len() >= 25 && bytes[..8] == SIGNATURE && &bytes[12..16] == b"IHDR" && bytes[24] == 16
}

/// 画像の寸法（画素は展開しない）。
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), Problem> {
    let (w, h) = decoder(bytes)?.dimensions();
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return Err(Problem::Size);
    }
    Ok((w, h))
}

/// PNG を straight RGBA8（上の行が先）で読む。寸法を先に見て、確保にも上限を持つ。
pub fn decode(bytes: &[u8]) -> Result<image::RgbaImage, Problem> {
    let mut decoder = decoder(bytes)?;
    let (w, h) = decoder.dimensions();
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return Err(Problem::Size);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(1 << 30);
    decoder
        .set_limits(limits)
        .map_err(|_| Problem::Unreadable)?;
    Ok(image::DynamicImage::from_decoder(decoder)
        .map_err(|_| Problem::Unreadable)?
        .into_rgba8())
}

/// 行の並びを上下逆にする（1 行は `stride` バイト）。文書の向き（下の行が先）と画像の向き（上の行が先）を入れ替える。
pub fn flip_rows(raw: &mut [u8], stride: usize) {
    let rows = raw.len() / stride;
    for y in 0..rows / 2 {
        let (head, tail) = raw.split_at_mut((rows - 1 - y) * stride);
        head[y * stride..(y + 1) * stride].swap_with_slice(&mut tail[..stride]);
    }
}

