//! 画素の合成の式: source-over と合成モード・クリッピング・調整レイヤーの混ぜ・通過のグループのフェード。
//!
//! 保存したままの RGB の空間で、W3C の source-over（部分的なアルファの項を含む）に、分離できるモードは Photoshop の式
//! （ソフトライトも Photoshop のもの）、色相・彩度・カラー・輝度は W3C の非分離の式（輝度 0.3/0.59/0.11）を使う。
//! 計算は f32 で、結果はレイヤーごとに RGBA8 へ丸める。式は 1 つ（[`lanes`] と行の核の `*_block`）で、画素ごとの関数（[`blend`] など）・
//! 行の核（[`blend_row`] など）のスカラー・SSE4.1・AVX2・NEON の道のどれも同じ関数を通るので、道とスレッド数によらず同じバイトになる
//! （演算は IEEE の四則・平方根・floor・比較・選択だけ。積和の命令は使わない）。
//!
//! この式がこの crate の合成の正本。PSD の取り込みの照らし（pigmentra-io）もこの関数を呼ぶ。ブラシが描く画素の重ね（Normal）と
//! フェードも、同じ N 画素の式（`blend_block`・`fade_block`）を通る。

use crate::types::{BlendMode, Rgba8};

#[doc(hidden)]
pub mod lanes;
pub mod rows;

#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub use rows::scalar_steps;
#[doc(hidden)]
pub use rows::{blend_block, fade_block, mix_row_at, simd_step};

/// 画素の計算（合成・調整・フィルター・Normal チャンネル）が使っている SIMD の道の名前（x86_64 は `"avx2"`・`"sse41"`、aarch64 は `"neon"`、
/// どの CPU でも `"scalar"`）。診断と計測用。CPU が持つ一番広い道を選び、環境変数 `PIGMENTRA_SIMD` で下げられる。
pub fn simd_level_name() -> &'static str {
    crate::math::simd::level().name()
}
pub use rows::{blend_row, clip_row, fade_row, RowAmount};

/// Darker/Lighter Color の和の比較と HardMix の境の余裕（半段）。和は 8 bit の値の和なので、違えば 1/255 以上離れている。
pub(crate) const TIE_MARGIN: f32 = 0.5 / 255.0;
/// これより小さい a·c は非正規化数になり得るので、下が透明のときの近道を使わない（f32 の正規化数の下限 約 1.2e-38 より十分上）。
#[doc(hidden)]
pub const MIN_SHORTCUT_ALPHA: f32 = 1e-30;

/// 下（destination）に上（source）を不透明度 opacity・モード mode で重ねる。opacity は 0〜1（f32 へ丸めて使う）。
#[inline]
pub fn blend(destination: Rgba8, source: Rgba8, opacity: f64, mode: BlendMode) -> Rgba8 {
    rows::blend_pixel(destination, source, opacity, mode)
}

/// クリッピングされたレイヤーの色をクリッピングの下地へ重ねる。下地のアルファはそのまま（下地の外へは描かない）。
#[inline]
pub fn clip_onto(group: Rgba8, clipped: Rgba8, amount: f64, mode: BlendMode) -> Rgba8 {
    rows::clip_pixel(group, clipped, amount, mode)
}

/// below + (B(below, over) − below) × amount を成分ごとに 1 回で丸める。アルファは below のもの。量が 0 以下・below が
/// 完全に透明なら below のまま（調整レイヤーの合成）。
#[inline]
pub fn mix_rgb(below: Rgba8, over: Rgba8, amount: f64, mode: BlendMode) -> Rgba8 {
    rows::mix_pixel(below, over, amount, mode)
}

/// 下と中身を amount で混ぜる（プリマルチプライドの補間。透明な側がもう片方を暗くしない）。
#[inline]
pub fn fade(backdrop: Rgba8, inner: Rgba8, amount: f64) -> Rgba8 {
    rows::fade_pixel(backdrop, inner, amount)
}
