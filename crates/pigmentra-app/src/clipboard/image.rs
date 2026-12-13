//! 写し（core の `PixelClipboard`。左下原点・下の行が先）と OS の画像（上の行が先）の変換、と OS の画像の指紋。

use std::hash::{DefaultHasher, Hash, Hasher};

use pigmentra_core::{Channel, CoreError, PixelClipboard};

use super::os::ClipImage;

/// 写しを OS の画像（straight RGBA8、上の行から）にする。
pub fn to_image(clip: &PixelClipboard) -> ClipImage {
    let (width, height) = (clip.width(), clip.height());
    ClipImage {
        width,
        height,
        rgba: flip_rows(clip.pixels(), width as usize * 4),
    }
}

/// OS の画像を、外の画像の写し（`PixelClipboard::from_image`）にする。行はその場で並べ替える（画像を読んだ分のほかに、画像の大きさの
/// メモリを確保しない）。
pub fn from_image(mut image: ClipImage, channel: Channel) -> Result<PixelClipboard, CoreError> {
    flip_rows_in_place(&mut image.rgba, image.width as usize * 4);
    PixelClipboard::from_image(image.width, image.height, image.rgba, channel)
}

/// 行の並びを逆にした複製（上から ↔ 下から）。写しは共有なので、OS へ書く画像は複製を作る。
#[doc(hidden)]
pub fn flip_rows(pixels: &[u8], row_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    for row in pixels.chunks_exact(row_bytes).rev() {
        out.extend_from_slice(row);
    }
    out
}

/// 行の並びをその場で逆にする。
#[doc(hidden)]
pub fn flip_rows_in_place(pixels: &mut [u8], row_bytes: usize) {
    if row_bytes == 0 {
        return;
    }
    let rows = pixels.len() / row_bytes;
    for top in 0..rows / 2 {
        let (upper, lower) = pixels.split_at_mut((rows - 1 - top) * row_bytes);
        upper[top * row_bytes..(top + 1) * row_bytes].swap_with_slice(&mut lower[..row_bytes]);
    }
}

/// OS の画像の指紋。透明な画素の RGB は OS の側（ほかのアプリ・形式の変換）で落ちることがあるので入れない。アプリが最後に書いた
/// 画像と、今 OS にある画像が同じかを見るのに使う（同じなら、透明画素の RGB まで正確なアプリの中の写しを貼る）。
pub fn fingerprint(image: &ClipImage) -> u64 {
    let mut hasher = DefaultHasher::new();
    (image.width, image.height).hash(&mut hasher);
    let mut block = [0u8; 4096];
    for chunk in image.rgba.chunks(block.len()) {
        let block = &mut block[..chunk.len()];
        block.copy_from_slice(chunk);
        for pixel in block.as_chunks_mut::<4>().0 {
            if pixel[3] == 0 {
                pixel[..3].fill(0);
            }
        }
        hasher.write(block);
    }
    hasher.finish()
}
