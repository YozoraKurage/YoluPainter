//! 色調補正の追加の 6 種（グラデーションマップ・トーンカーブ・カラーバランス・明るさ/コントラスト・2 値化・ポスタリゼーション）の値と式。
//!
//! **Rust 版だけの種類**（.pgt の種類の番号は 64 から。C# の 0〜2 とは重ならず、Unity 版は読めない）。調整レイヤー（[`super::AdjustmentSettings`]）と
//! フィルターの段（`filter::Settings`）が同じ型を使うので、式を二重に持たない。値は作るときに検査し、作った後は変えない。
//!
//! 式はこのツールの定義で、Photoshop・CLIP STUDIO の同じ名前の調整と一致するとは言わない。画素ごとの点の処理で、符号化したままの
//! （ガンマをかけたままの）RGB のバイトに当て、アルファは変えない。どれも決定的で、スレッド数・タイルの区切りで結果は変わらない。
//! 重い計算（ランプ・曲線・べき乗）は作るときに 256 の表へ引き、画素ごとの処理は表を引くだけの整数の計算にする。
//!
//! - **輝度**（[`luminance`]）: Rec.709 の重み（0.2126・0.7152・0.0722）を符号化したままの RGB のバイトに整数で当てた 0〜255。灰色（R=G=B）は値のまま
//!   返る（スカラーのチャンネルで 2 値化・グラデーションマップの入力が値そのものになる）。Rec.709 にしたのは、ランプの「データのチャンネルを輝度の灰色で
//!   見せる」計算（`generator::Ramp` の `scalar`）と同じ重みで、アプリの中で輝度が 2 通りにならないため。
//! - **グラデーションマップ**: 輝度 → ランプ（値のカーブ・色・不透明度）。「逆向き」は輝度を 255 − 輝度にする。ランプの不透明度は元の色へ戻す割合
//!   （結果 = 元の色 × (1 − 不透明度) + ランプの色 × 不透明度）。
//! - **トーンカーブ**: 各チャンネルの曲線を先に、RGB 全体の曲線を後に当てる（`合成(チャンネル(値))`）。スカラーのチャンネルは RGB 全体の曲線だけ。
//! - **カラーバランス**: 画素の輝度 y で 3 つの範囲の重み（シャドウ (1 − y)²・中間 4y(1 − y)・ハイライト y²）を決め、範囲ごとの
//!   シアン/レッド・マゼンタ/グリーン・イエロー/ブルー（−100〜100）の重ね合わせ × 0.3 を R・G・B に足す。「輝度を保つ」は足した後の輝度を元の輝度へ
//!   同じ量だけ戻す（0〜1 へ収める前に戻すので、収めて飽和した分は戻らない）。
//! - **明るさ/コントラスト**（明るさ −150〜150・コントラスト −50〜100、Photoshop の幅。旧式は持たない）: まずコントラスト（0.5 を中心に傾き 2^(コントラスト/50) で
//!   伸ばし、0〜1 に収める）、次に明るさ（べき乗 v^(2^(−明るさ/75))。0 と 1 は動かさず、中間を持ち上げる・沈める）。
//! - **2 値化**（しきい値 1〜255）: 輝度 ≥ しきい値なら白、そうでなければ黒。
//! - **ポスタリゼーション**（階調 2〜255）: チャンネルごとに 0〜255 を n 段へ分け（段 = min(floor(v × n / 255), n − 1)）、段の値を 0〜255 に均等に置く。

use crate::curve::Curve;
use crate::error::CoreError;
use crate::generator::Ramp;
use crate::math::{clamp01, require_finite, to_byte, UNIT};
use crate::ranges;
use crate::types::Rgba8;
use crate::Reason;
use std::sync::Arc;

/// 輝度（0〜255）。Rec.709 の重みを整数（2126・7152・722 / 10000、四捨五入）で当てる。灰色（R=G=B=v）は v。
#[inline]
pub fn luminance(c: Rgba8) -> u8 {
    ((2126 * u32::from(c.r) + 7152 * u32::from(c.g) + 722 * u32::from(c.b) + 5000) / 10000) as u8
}

// ───────── グラデーションマップ ─────────

/// グラデーションマップ（輝度 → ランプ）。作るとき 256 の輝度ぶんの表（ランプの値のカーブと色・不透明度を引いた結果）を作る。
#[derive(Clone, Debug)]
pub struct GradientMap {
    ramp: Ramp,
    reverse: bool,
    /// 輝度 → ランプの色（R, G, B）と不透明度（A）。
    table: Arc<[[u8; 4]; 256]>,
}

impl PartialEq for GradientMap {
    fn eq(&self, other: &Self) -> bool {
        self.ramp == other.ramp && self.reverse == other.reverse
    }
}

impl GradientMap {
    pub fn new(ramp: Ramp, reverse: bool) -> Self {
        let mut table = [[0u8; 4]; 256];
        for (l, e) in table.iter_mut().enumerate() {
            let t = if reverse { UNIT[255 - l] } else { UNIT[l] };
            let c = ramp
                .evaluate(t, false)
                .expect("輝度は有限なのでランプの評価は失敗しない");
            *e = [c.r, c.g, c.b, c.a];
        }
        Self {
            ramp,
            reverse,
            table: Arc::new(table),
        }
    }
    pub fn ramp(&self) -> &Ramp {
        &self.ramp
    }
    pub fn reverse(&self) -> bool {
        self.reverse
    }
    /// 調整した色（アルファはそのまま）。ランプの不透明度で元の色へ戻す。
    #[inline]
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        let [r, g, b, a] = self.table[luminance(c) as usize];
        let (a, inv) = (u32::from(a), 255 - u32::from(a));
        let mix = |orig: u8, mapped: u8| {
            ((u32::from(orig) * inv + u32::from(mapped) * a + 127) / 255) as u8
        };
        Rgba8::new(mix(c.r, r), mix(c.g, g), mix(c.b, b), c.a)
    }
    /// 履歴に積む大きさ（ランプ・表・本体）。
    pub fn byte_size(&self) -> u64 {
        32 + 1024 + self.ramp.byte_size()
    }
}

// ───────── トーンカーブ ─────────

/// トーンカーブの曲線の選び（RGB 全体と R・G・B）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToneChannel {
    Composite,
    Red,
    Green,
    Blue,
}

impl ToneChannel {
    pub const ALL: [ToneChannel; 4] = [Self::Composite, Self::Red, Self::Green, Self::Blue];
    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug)]
struct ToneTables {
    /// RGB 全体の曲線だけ（スカラーのチャンネル用）。
    composite: [u8; 256],
    /// チャンネルの曲線の後に RGB 全体の曲線を当てた表。
    red: [u8; 256],
    green: [u8; 256],
    blue: [u8; 256],
}

fn curve_table(curve: &Curve) -> [u8; 256] {
    let mut t = [0u8; 256];
    for (i, v) in t.iter_mut().enumerate() {
        *v = to_byte(curve.value_unchecked(UNIT[i]));
    }
    t
}

/// トーンカーブ（RGB 全体と R・G・B の 4 本の曲線）。
#[derive(Clone, Debug)]
pub struct ToneCurves {
    curves: [Curve; 4],
    tables: Arc<ToneTables>,
}

impl PartialEq for ToneCurves {
    fn eq(&self, other: &Self) -> bool {
        self.curves == other.curves
    }
}

impl Default for ToneCurves {
    fn default() -> Self {
        Self::identity()
    }
}

impl ToneCurves {
    pub fn new(composite: Curve, red: Curve, green: Curve, blue: Curve) -> Self {
        let curves = [composite, red, green, blue];
        let comp = curve_table(&curves[0]);
        let chain = |channel: &Curve| {
            let first = curve_table(channel);
            let mut t = [0u8; 256];
            for (v, f) in t.iter_mut().zip(first) {
                *v = comp[f as usize];
            }
            t
        };
        let tables = ToneTables {
            composite: comp,
            red: chain(&curves[1]),
            green: chain(&curves[2]),
            blue: chain(&curves[3]),
        };
        Self {
            curves,
            tables: Arc::new(tables),
        }
    }
    /// 4 本とも直線（何も変えない）。
    pub fn identity() -> Self {
        Self::new(
            Curve::identity(),
            Curve::identity(),
            Curve::identity(),
            Curve::identity(),
        )
    }
    pub fn curve(&self, channel: ToneChannel) -> &Curve {
        &self.curves[channel.index()]
    }
    /// 1 本だけ差し替えた新しい値。
    pub fn with_curve(&self, channel: ToneChannel, curve: Curve) -> Self {
        let mut curves = self.curves.clone();
        curves[channel.index()] = curve;
        let [c, r, g, b] = curves;
        Self::new(c, r, g, b)
    }
    /// 4 本とも直線か。
    pub fn is_identity(&self) -> bool {
        self.curves.iter().all(Curve::is_identity)
    }
    /// 色のチャンネル: R・G・B の曲線を先に、RGB 全体の曲線を後に当てる（アルファはそのまま）。
    #[inline]
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        let t = &self.tables;
        Rgba8::new(
            t.red[c.r as usize],
            t.green[c.g as usize],
            t.blue[c.b as usize],
            c.a,
        )
    }
    /// スカラー（灰色）のチャンネル: RGB 全体の曲線だけ。
    #[inline]
    pub fn apply_scalar(&self, c: Rgba8) -> Rgba8 {
        let t = &self.tables.composite;
        Rgba8::new(t[c.r as usize], t[c.g as usize], t[c.b as usize], c.a)
    }
    /// 履歴に積む大きさ（4 本の曲線と表）。
    pub fn byte_size(&self) -> u64 {
        32 + 1024 + self.curves.iter().map(Curve::byte_size).sum::<u64>()
    }
}

// ───────── カラーバランス ─────────

/// カラーバランスの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BalanceRange {
    Shadows,
    Midtones,
    Highlights,
}

impl BalanceRange {
    pub const ALL: [BalanceRange; 3] = [Self::Shadows, Self::Midtones, Self::Highlights];
}

/// カラーバランス: 範囲ごとの [シアン(−)/レッド(+), マゼンタ(−)/グリーン(+), イエロー(−)/ブルー(+)]（−100〜100）と、輝度を保つか。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorBalance {
    values: [[f64; 3]; 3],
    preserve_luminosity: bool,
}

impl ColorBalance {
    /// スライダー 100 が重み 1 の所で動かす量（0〜1 の値に対して）。
    pub(super) const SCALE: f64 = 0.3;
    pub const RANGE: f64 = 100.0;

    pub fn new(
        shadows: [f64; 3],
        midtones: [f64; 3],
        highlights: [f64; 3],
        preserve_luminosity: bool,
    ) -> Result<Self, CoreError> {
        let values = [shadows, midtones, highlights];
        for v in values.iter().flatten() {
            require_finite(*v, Reason::ColorBalance)?;
            if !(-Self::RANGE..=Self::RANGE).contains(v) {
                return Err(CoreError::InvalidArgument(Reason::ColorBalanceRange));
            }
        }
        Ok(Self {
            values,
            preserve_luminosity,
        })
    }
    /// 何も動かさない（輝度を保つ）。
    pub fn neutral() -> Self {
        Self {
            values: [[0.0; 3]; 3],
            preserve_luminosity: true,
        }
    }
    pub fn values(&self, range: BalanceRange) -> [f64; 3] {
        self.values[range as usize]
    }
    pub fn preserve_luminosity(&self) -> bool {
        self.preserve_luminosity
    }
    /// 1 つの範囲だけ差し替えた新しい値（範囲外は断る）。
    pub fn with_range(&self, range: BalanceRange, values: [f64; 3]) -> Result<Self, CoreError> {
        let mut all = self.values;
        all[range as usize] = values;
        Self::new(all[0], all[1], all[2], self.preserve_luminosity)
    }
    pub fn with_preserve_luminosity(&self, preserve: bool) -> Self {
        Self {
            preserve_luminosity: preserve,
            ..*self
        }
    }
    /// 何も動かさない値か（輝度を保つかは問わない）。
    pub fn is_neutral(&self) -> bool {
        self.values.iter().flatten().all(|v| *v == 0.0)
    }
    /// 調整した色（アルファはそのまま）。f32 の式（[`super::rows`]、行の核と同じ関数）。
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        if self.is_neutral() {
            return c;
        }
        super::rows::color_balance_pixel(&self.values, self.preserve_luminosity, c)
    }
    pub fn byte_size(&self) -> u64 {
        96
    }
    /// 行の核（SIMD）が同じ式をレーンで計算するために、範囲ごとの値と「輝度を保つ」を渡す。
    #[doc(hidden)]
    pub fn parts(&self) -> (&[[f64; 3]; 3], bool) {
        (&self.values, self.preserve_luminosity)
    }
}

// ───────── 明るさ/コントラスト ─────────

/// 明るさ/コントラスト。作るとき 256 の表を作る。
#[derive(Clone, Debug)]
pub struct BrightnessContrast {
    brightness: f64,
    contrast: f64,
    table: Arc<[u8; 256]>,
}

impl PartialEq for BrightnessContrast {
    fn eq(&self, other: &Self) -> bool {
        self.brightness == other.brightness && self.contrast == other.contrast
    }
}

impl BrightnessContrast {
    pub const BRIGHTNESS: std::ops::RangeInclusive<f64> = -150.0..=150.0;
    pub const CONTRAST: std::ops::RangeInclusive<f64> = -50.0..=100.0;

    pub fn new(brightness: f64, contrast: f64) -> Result<Self, CoreError> {
        require_finite(brightness, Reason::Brightness)?;
        require_finite(contrast, Reason::Contrast)?;
        if !Self::BRIGHTNESS.contains(&brightness) || !Self::CONTRAST.contains(&contrast) {
            return Err(CoreError::InvalidArgument(Reason::BrightnessContrastRange));
        }
        let slope = (contrast / 50.0).exp2();
        let exponent = (-brightness / 75.0).exp2();
        let mut table = [0u8; 256];
        for (i, e) in table.iter_mut().enumerate() {
            let stretched = clamp01((UNIT[i] - 0.5) * slope + 0.5);
            *e = to_byte(stretched.powf(exponent));
        }
        Ok(Self {
            brightness,
            contrast,
            table: Arc::new(table),
        })
    }
    pub fn brightness(&self) -> f64 {
        self.brightness
    }
    pub fn contrast(&self) -> f64 {
        self.contrast
    }
    #[inline]
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        let t = &self.table;
        Rgba8::new(t[c.r as usize], t[c.g as usize], t[c.b as usize], c.a)
    }
    pub fn byte_size(&self) -> u64 {
        32 + 256
    }
}

// ───────── 2 値化 ─────────

/// 2 値化（輝度 ≥ しきい値なら白、そうでなければ黒）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Threshold {
    level: u8,
}

impl Threshold {
    pub fn new(level: u32) -> Result<Self, CoreError> {
        if !ranges::THRESHOLD_LEVEL.contains(&level) {
            return Err(CoreError::InvalidArgument(Reason::ThresholdRange));
        }
        Ok(Self { level: level as u8 })
    }
    pub fn level(&self) -> u32 {
        u32::from(self.level)
    }
    #[inline]
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        let v = if luminance(c) >= self.level { 255 } else { 0 };
        Rgba8::new(v, v, v, c.a)
    }
    pub fn byte_size(&self) -> u64 {
        32
    }
}

// ───────── ポスタリゼーション ─────────

/// ポスタリゼーション（チャンネルごとに n 段）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posterize {
    levels: u8,
}

impl Posterize {
    pub fn new(levels: u32) -> Result<Self, CoreError> {
        if !ranges::POSTERIZE_LEVELS.contains(&levels) {
            return Err(CoreError::InvalidArgument(Reason::PosterizeLevelsRange));
        }
        Ok(Self {
            levels: levels as u8,
        })
    }
    pub fn levels(&self) -> u32 {
        u32::from(self.levels)
    }
    #[inline]
    fn channel(&self, v: u8) -> u8 {
        let n = u32::from(self.levels);
        let step = (u32::from(v) * n / 255).min(n - 1);
        ((step * 255 + (n - 1) / 2) / (n - 1)) as u8
    }
    #[inline]
    pub fn apply(&self, c: Rgba8) -> Rgba8 {
        Rgba8::new(self.channel(c.r), self.channel(c.g), self.channel(c.b), c.a)
    }
    /// 0〜255 → 結果の 256 の表（`apply` の 1 チャンネルの式を全値で引いたもの）。
    pub(super) fn table(&self) -> [u8; 256] {
        let mut t = [0u8; 256];
        for (v, e) in t.iter_mut().enumerate() {
            *e = self.channel(v as u8);
        }
        t
    }
    pub fn byte_size(&self) -> u64 {
        32
    }
}
