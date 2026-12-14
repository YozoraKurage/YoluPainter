//! 0.5.0 の Generator の種類（Rust 版だけ）: 模様（66）・アイランドごとのばらつき（67）・ライト（68）・マスクの組み立て（69）。
//!
//! - 模様は UV の空間の繰り返し（縞・市松・水玉・縁・格子）。マップを読まない。
//! - ライトは焼いたワールドの法線と光の向きの内積（`softness` で明暗の境を回り込ませる、`ambient` で底上げ）。
//! - マスクの組み立ては、焼いた曲率・AO・位置の高さ・厚みを、それぞれ位置とコントラストで 0〜1 にし（ヒストグラムスキャンと同じ式）、
//!   重みを付けて掛け合わせる・最大・足す。重みが 0 のマップは読まない（無くても断らない）。
//! - アイランドごとのばらつきは、モデルの UV アイランドの番号とシードから決まる一様な乱数の値（アイランドの中は同じ値）。アイランドの番号は
//!   `geometry::IslandMap`（モデルが同じなら解像度によらず同じ番号）から読む。
//!
//! 式は + − × ÷ sqrt floor と多項式の sin・cos（`noisefn::sin_cos_deg`）だけで、画素ごとに座標・マップの値だけから決まる。SIMD にしない
//! （行の評価も 1 画素ずつこの式を呼ぶ）ので、道によらず同じ値。

use super::noisefn::{cell_hash, sin_cos_deg};
use super::{unit, Error, MapKind};
use crate::math::clamp01;
use crate::ranges;
use crate::Reason;

/// 模様の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PatternShape {
    Stripes = 0,
    Checker = 1,
    Dots = 2,
    Border = 3,
    Grid = 4,
}
impl PatternShape {
    pub const ALL: [PatternShape; 5] = [
        PatternShape::Stripes,
        PatternShape::Checker,
        PatternShape::Dots,
        PatternShape::Border,
        PatternShape::Grid,
    ];
    pub fn from_index(i: i64) -> Option<Self> {
        Self::ALL.get(usize::try_from(i).ok()?).copied()
    }
}

/// 模様（`Kind::Pattern`）の設定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    pub shape: PatternShape,
    /// UV の 0〜1 に繰り返す回数（1〜512）。縁は使わない。
    pub scale: f64,
    /// 回転（度。0〜360）。縁は使わない。
    pub angle: f64,
    /// 縞・水玉・格子の太さ、縁の幅（1 つの繰り返しに対する割合。0〜1）。市松は使わない。
    pub width: f64,
    /// 境目のぼかし（0〜1。1 つの繰り返しの半分まで）。
    pub softness: f64,
    /// 模様をずらす量（1 つの繰り返しに対する割合。0〜1）。
    pub offset: [f64; 2],
}
impl Default for Pattern {
    fn default() -> Self {
        Self {
            shape: PatternShape::Stripes,
            scale: 8.,
            angle: 0.,
            width: 0.5,
            softness: 0.,
            offset: [0.; 2],
        }
    }
}
impl Pattern {
    pub(super) fn validate(&self) -> Result<(), Error> {
        let within = |v: f64, r: std::ops::RangeInclusive<f64>| v.is_finite() && r.contains(&v);
        if !within(self.scale, ranges::PATTERN_SCALE)
            || !within(self.angle, ranges::TURN_DEGREES)
            || !unit(self.width)
            || !unit(self.softness)
            || !self.offset.iter().all(|v| unit(*v))
        {
            return Err(Error::Invalid(Reason::PatternSettingsRange));
        }
        Ok(())
    }
    /// UV（0〜1。左下が原点）での値（0〜1）。
    pub fn value(&self, u: f64, v: f64) -> f64 {
        // 内側を正とする距離（1 つの繰り返しの単位。縁は UV の単位）
        let distance = if self.shape == PatternShape::Border {
            self.width * 0.5 - u.min(1. - u).min(v).min(1. - v)
        } else {
            let (sin, cos) = sin_cos_deg(self.angle);
            let (cu, cv) = (u - 0.5, v - 0.5);
            let px = (cos * cu - sin * cv) * self.scale + 0.5 * self.scale + self.offset[0];
            let py = (sin * cu + cos * cv) * self.scale + 0.5 * self.scale + self.offset[1];
            let (fx, fy) = (px - px.floor(), py - py.floor());
            match self.shape {
                PatternShape::Stripes => self.width * 0.5 - (fx - 0.5).abs(),
                PatternShape::Dots => {
                    let (dx, dy) = (fx - 0.5, fy - 0.5);
                    self.width * 0.5 - (dx * dx + dy * dy).sqrt()
                }
                PatternShape::Grid => {
                    let edge = fx.min(1. - fx).min(fy).min(1. - fy);
                    self.width * 0.5 - edge
                }
                // 市松: 升の色で内外、升の境からの距離
                _ => {
                    let edge = fx.min(1. - fx).min(fy).min(1. - fy);
                    let odd = (px.floor() + py.floor()).rem_euclid(2.) != 0.;
                    if odd {
                        edge
                    } else {
                        -edge
                    }
                }
            }
        };
        let half = self.softness * 0.5;
        if half <= 0. {
            return if distance > 0. { 1. } else { 0. };
        }
        let t = clamp01((distance + half) / (2. * half));
        t * t * (3. - 2. * t)
    }
}

/// ライト（`Kind::Light`）の設定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// 光の来る向きの水平の角度（度。0〜360。0 が +Z、90 が +X）。
    pub azimuth: f64,
    /// 光の高さ（度。0 が水平、90 が真上 +Y）。
    pub elevation: f64,
    /// 明暗の境の回り込み（0〜1。0 は内積の 0 で切り、1 は裏側まで半分の明るさで回り込む）。
    pub softness: f64,
    /// 暗い所の底上げ（0〜1）。
    pub ambient: f64,
}
impl Default for Light {
    fn default() -> Self {
        Self {
            azimuth: 45.,
            elevation: 45.,
            softness: 0.2,
            ambient: 0.,
        }
    }
}
impl Light {
    pub(super) fn validate(&self) -> Result<(), Error> {
        let within = |v: f64, r: std::ops::RangeInclusive<f64>| v.is_finite() && r.contains(&v);
        if !within(self.azimuth, ranges::TURN_DEGREES)
            || !within(self.elevation, ranges::LIGHT_ELEVATION)
            || !unit(self.softness)
            || !unit(self.ambient)
        {
            return Err(Error::Invalid(Reason::LightSettingsRange));
        }
        Ok(())
    }
    /// 光の来る向き（単位ベクトル。Y が上）。
    pub fn direction(&self) -> [f64; 3] {
        let (sin_az, cos_az) = sin_cos_deg(self.azimuth);
        let (sin_el, cos_el) = sin_cos_deg(self.elevation);
        [cos_el * sin_az, sin_el, cos_el * cos_az]
    }
    /// 法線（焼いたマップの u16 の 3 成分）での値。向きの定まらない法線は None。
    pub fn value(&self, normal: [f64; 3], direction: [f64; 3]) -> Option<f64> {
        let [nx, ny, nz] = normal.map(|v| v / 65535. * 2. - 1.);
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len <= 1e-9 {
            return None;
        }
        let dot = (nx * direction[0] + ny * direction[1] + nz * direction[2]) / len;
        let lit = clamp01((dot + self.softness) / (1. + self.softness));
        Some(self.ambient + (1. - self.ambient) * lit)
    }
}

/// マスクの組み立ての合わせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MaskCombine {
    /// 重みを付けて掛ける（重み 0 は 1 を掛ける）。
    Multiply = 0,
    /// 重みを掛けた値の最大。
    Max = 1,
    /// 重みを掛けた値の和（1 まで）。
    Add = 2,
}
impl MaskCombine {
    pub const ALL: [MaskCombine; 3] = [MaskCombine::Multiply, MaskCombine::Max, MaskCombine::Add];
    pub fn from_index(i: i64) -> Option<Self> {
        Self::ALL.get(usize::try_from(i).ok()?).copied()
    }
}

/// マスクの組み立ての 1 つのマップの読み方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskInput {
    /// 重み（0〜1。0 はこのマップを読まない）。
    pub weight: f64,
    /// どの値から上を 1 へ寄せるか（0〜1）。
    pub level: f64,
    /// 境目の鋭さ（0〜1。0 は値のまま）。
    pub contrast: f64,
    pub invert: bool,
}
impl MaskInput {
    const fn new(weight: f64) -> Self {
        Self {
            weight,
            level: 0.5,
            contrast: 0.,
            invert: false,
        }
    }
    /// 0〜1 の値をレベルで 0〜1 にする（ヒストグラムスキャンと同じ: 幅 w = max(1 − contrast, 1/255)）。
    fn level(&self, v: f64) -> f64 {
        let w = (1. - self.contrast).max(1. / 255.);
        let t = clamp01((v - (self.level - w / 2.)) / w);
        if self.invert {
            1. - t
        } else {
            t
        }
    }
}

/// マスクの組み立て（`Kind::MaskBuilder`）の設定。マップの並びは `MaskBuilder::MAPS`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskBuilder {
    /// 曲率・AO・位置の高さ・厚みの順。
    pub inputs: [MaskInput; 4],
    pub combine: MaskCombine,
}
impl Default for MaskBuilder {
    fn default() -> Self {
        Self {
            inputs: [
                MaskInput::new(1.),
                MaskInput::new(0.),
                MaskInput::new(0.),
                MaskInput::new(0.),
            ],
            combine: MaskCombine::Multiply,
        }
    }
}
impl MaskBuilder {
    /// 読むマップ（`inputs` と同じ並び）。
    pub const MAPS: [MapKind; 4] = [
        MapKind::Curvature,
        MapKind::AmbientOcclusion,
        MapKind::Position,
        MapKind::Thickness,
    ];
    pub(super) fn validate(&self) -> Result<(), Error> {
        if !self
            .inputs
            .iter()
            .all(|i| unit(i.weight) && unit(i.level) && unit(i.contrast))
        {
            return Err(Error::Invalid(Reason::MaskBuilderSettingsRange));
        }
        Ok(())
    }
    /// 重みが 0 でないマップ。
    pub fn used(&self) -> Vec<MapKind> {
        Self::MAPS
            .iter()
            .zip(&self.inputs)
            .filter(|(_, i)| i.weight > 0.)
            .map(|(k, _)| *k)
            .collect()
    }
    /// マップの値（0〜1。位置は高さ Y）からの値。`read` は読むマップ（重みが 0 でないもの）の値を返し、被覆の無い画素は None。
    pub fn value(&self, mut read: impl FnMut(MapKind) -> Option<f64>) -> Option<f64> {
        let mut out = match self.combine {
            MaskCombine::Multiply => 1.,
            _ => 0.,
        };
        for (kind, input) in Self::MAPS.iter().zip(&self.inputs) {
            if input.weight <= 0. {
                continue;
            }
            let t = input.level(read(*kind)?);
            out = match self.combine {
                MaskCombine::Multiply => out * (1. - input.weight + input.weight * t),
                MaskCombine::Max => out.max(input.weight * t),
                MaskCombine::Add => out + input.weight * t,
            };
        }
        Some(clamp01(out))
    }
}

/// アイランドごとのばらつき（`Kind::UvIslandVariation`）の設定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandVariation {
    /// 乱数の種（同じシード・同じモデルなら同じ値）。
    pub seed: i32,
    /// 値の下端（0〜1）。
    pub min: f64,
    /// 値の上端（0〜1。`min` 以上。等しければアイランドによらず同じ値）。
    pub max: f64,
}
impl Default for IslandVariation {
    fn default() -> Self {
        Self {
            seed: 0,
            min: 0.,
            max: 1.,
        }
    }
}
impl IslandVariation {
    pub(super) fn validate(&self) -> Result<(), Error> {
        if !unit(self.min) || !unit(self.max) || self.min > self.max {
            return Err(Error::Invalid(Reason::IslandVariationRange));
        }
        Ok(())
    }
    /// シードから引く乱数の種（重ねるノイズと同じ混ぜ方の 1 つ目）。アイランドごとの値はこれとアイランドの番号で決まる。
    pub(super) fn stream(&self) -> u32 {
        super::noise::seeds(self.seed)[0]
    }
    /// アイランドの番号 `island`（1 から）の基底の値（`min + (max − min) × u`。レベル・反転の前）。u はアイランドの番号とシードの一様な乱数（[0, 1)）。
    pub fn value(&self, island: u32) -> f64 {
        self.value_in(self.stream(), island)
    }
    /// [`Self::value`] を、前もって引いた乱数の種 `stream`（[`Self::stream`]）で。u は格子の hash（ノイズの格子の角と同じ `cell_hash`）の
    /// 32 bit を 2^-32 倍したもの（u32 → f64 と 2 の冪の掛け算は丸めが無いので、道・環境によらず同じ値）。
    pub(super) fn value_in(&self, stream: u32, island: u32) -> f64 {
        let u = f64::from(cell_hash(stream, island as i32, 0, 0)) * (1. / 4_294_967_296.);
        self.min + (self.max - self.min) * u
    }
}

