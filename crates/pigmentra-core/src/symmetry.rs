//! 2D の対称（C# の CanvasSymmetry・BrushStroke.Symmetry）。
//!
//! 文書の画素の座標で、中心のまわりの直交変換（鏡映と回転）の組を作り、ブラシの各ダブを全部の写しへ置く。写しの画素は、画素の
//! 中心を逆に写した元のダブの上の位置で被覆率を測る（筆先の画像を補間し直さない）。写しが重なる画素は大きい方の被覆率で 1 回だけ
//! 塗る。放射状の写しの角度は、四分の一周の倍数なら正確な値（cos・sin を通らない）、それ以外は libm の `cos`・`sin` を通る。
//! C# とのバイト一致を確かめたのは同じ libm（Linux の glibc）の上で、別の libm では 1 ULP ずれ得る。鏡映・四分の一周の倍数
//! だけの組（縦・横・両方、放射状の 2・4）は正確な値だけを通る。
//!
//! 線対称（[`SymmetryMode::Lines`]。Rust 版だけ）は、`count` 本（偶数）の線を中心から等しい角度で引き、最初の線を `angle`（度、+X から
//! 反時計回り）に置く。写しは二面体群の `count` 個で、`count / 2` 枚の鏡（軸の角度 `angle + 180 k / (count / 2)` 度）と `count / 2` 個の回転
//! （`360 k / (count / 2)` 度、k = 0 は恒等）。`Lines(2, 90°)` が縦、`Lines(2, 0°)` が横、`Lines(4, 0°)` が両方と同じ写しの集合になる。
//! 鏡映の係数は cos 2φ・sin 2φ なので、φ が 45° の倍数のときは正確な 0・±1 を使う（放射状の四分の一周と同じ扱い）。
//! ここは文書の画素の上（UV の平面）の対称だけを扱う。3D の面のストロークはダブの画素をまとめて `apply_dab` で塗り、`Brush.symmetry`
//! を見ない。3D の面のストロークに 2D の対称を当てるときは、面のストロークが塗る UV の画素（元と 3D の写し）を、同じ変換で UV の
//! 平面の上に写す（`geometry::uv_symmetry` の `copy_by_canvas`。面のストロークの `SurfaceStrokeOptions::canvas_symmetry`）。
//!
//! ```
//! use pigmentra_core::{Brush, BrushSettings, CanvasSymmetry, Document, SymmetryMode, glam::DVec2};
//! let mut doc = Document::new(64, 64).unwrap();
//! let layer = doc.add_layer("a").unwrap();
//! let mut brush = Brush::from(BrushSettings { radius: 3.0, ..BrushSettings::default() });
//! brush.symmetry = CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(32.0, 32.0), 2).unwrap();
//! let mut stroke = doc.begin_brush_stroke(layer, &brush).unwrap();
//! stroke.add_point(&mut doc, 10.5, 20.5, 1.0, DVec2::ZERO).unwrap();
//! doc.end_stroke(stroke).unwrap();
//! let l = doc.layer(layer).unwrap().surface(pigmentra_core::Channel::Color).unwrap();
//! assert_eq!(l.pixel(10, 20).unwrap(), l.pixel(53, 20).unwrap()); // 縦の軸 x = 32 で鏡に写る
//! ```

use crate::Reason;
use glam::DVec2;

use crate::error::CoreError;
use crate::math::require_finite;

/// 対称の種類（C# の CanvasSymmetryMode と同じ並び）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum SymmetryMode {
    /// 対称なし。
    #[default]
    None,
    /// 縦の軸（x = 中心）で左右に写す。
    Vertical,
    /// 横の軸（y = 中心）で上下に写す。
    Horizontal,
    /// 縦と横の両方（4 つ）。
    Both,
    /// 中心のまわりに count 個（2〜16）に回す。
    Radial,
    /// 線対称: 中心を通る `count` 本（偶数、2〜16）の線を等しい角度で引き、最初の線の角度が `angle`。写しは `count` 個（鏡と回転が半分ずつ）。
    /// Rust 版だけで、.pgt ではパスの対称の種類 5（正本の版 35）。
    Lines,
}

/// 対称の設定（C# の CanvasSymmetrySettings）。中心はキャンバスの画素の座標（画素の中心は整数 + 0.5）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasSymmetry {
    pub mode: SymmetryMode,
    pub center: DVec2,
    /// 放射状の写しの数（2〜16。ほかの種類でも範囲は確かめる、C# と同じ）。線対称では線の本数（偶数）。
    pub count: u32,
    /// 線対称の最初の線（鏡の軸）の角度。度、+X から反時計回り、−360〜360。線対称のほかの種類では写しに効かない（0 のままにする）。
    pub angle: f64,
}

impl Default for CanvasSymmetry {
    fn default() -> Self {
        CanvasSymmetry {
            mode: SymmetryMode::None,
            center: DVec2::ZERO,
            count: 2,
            angle: 0.0,
        }
    }
}

/// 中心の座標の範囲（C# と同じ）。
const MAX_CENTER: f64 = 10_000_000.0;
/// 線対称の角度の範囲（度）。
pub const MAX_ANGLE: f64 = 360.0;

impl CanvasSymmetry {
    /// 確かめてから作る（`angle` は 0。線対称は [`CanvasSymmetry::lines`]）。
    pub fn new(mode: SymmetryMode, center: DVec2, count: u32) -> Result<Self, CoreError> {
        let s = CanvasSymmetry {
            mode,
            center,
            count,
            angle: 0.0,
        };
        s.validate()?;
        Ok(s)
    }

    /// 線対称を確かめてから作る（`count` は偶数の 2〜16、`angle` は度）。
    pub fn lines(center: DVec2, count: u32, angle: f64) -> Result<Self, CoreError> {
        let s = CanvasSymmetry {
            mode: SymmetryMode::Lines,
            center,
            count,
            angle,
        };
        s.validate()?;
        Ok(s)
    }

    /// 対称が効くか（None 以外）。
    pub fn enabled(&self) -> bool {
        self.mode != SymmetryMode::None
    }

    /// 中心が有限で ±1e7 の中、写しの数が 2〜16（線対称は偶数）、角度が有限で ±360 度の中。
    pub fn validate(&self) -> Result<(), CoreError> {
        require_finite(self.center.x, Reason::SymmetryCenter)?;
        require_finite(self.center.y, Reason::SymmetryCenter)?;
        if self.center.x.abs() > MAX_CENTER || self.center.y.abs() > MAX_CENTER {
            return Err(CoreError::InvalidArgument(Reason::SymmetryCenterRange));
        }
        if !(2..=16).contains(&self.count) {
            return Err(CoreError::InvalidArgument(Reason::RadialSymmetryCountRange));
        }
        if self.mode == SymmetryMode::Lines && !self.count.is_multiple_of(2) {
            return Err(CoreError::InvalidArgument(
                Reason::LineSymmetryNeedsEvenLines,
            ));
        }
        require_finite(self.angle, Reason::SymmetryAngle)?;
        if self.angle.abs() > MAX_ANGLE {
            return Err(CoreError::InvalidArgument(Reason::SymmetryAngleRange));
        }
        Ok(())
    }

    /// 写しの変換（最初は恒等）。C# の Transforms と同じ並び・同じ係数（四分の一周の倍数は正確な 0・±1）。
    pub fn transforms(&self) -> Result<Vec<SymmetryTransform>, CoreError> {
        self.validate()?;
        let (cx, cy) = (self.center.x, self.center.y);
        let t = |a, b, c, d| SymmetryTransform { cx, cy, a, b, c, d };
        let mut v = vec![t(1.0, 0.0, 0.0, 1.0)];
        let m = self.mode;
        if m == SymmetryMode::Vertical || m == SymmetryMode::Both {
            v.push(t(-1.0, 0.0, 0.0, 1.0));
        }
        if m == SymmetryMode::Horizontal || m == SymmetryMode::Both {
            v.push(t(1.0, 0.0, 0.0, -1.0));
        }
        if m == SymmetryMode::Both {
            v.push(t(-1.0, 0.0, 0.0, -1.0));
        }
        if m == SymmetryMode::Radial {
            let n = self.count as i64;
            for i in 1..n {
                let (c, s) = turn(i, n);
                v.push(t(c, -s, s, c));
            }
        }
        if m == SymmetryMode::Lines {
            // m 個の回転（k = 0 は恒等）と m 枚の鏡（軸の角度 angle + 180 k / m 度）
            let m = (self.count / 2) as i64;
            for i in 1..m {
                let (c, s) = turn(i, m);
                v.push(t(c, -s, s, c));
            }
            for k in 0..m {
                // 鏡映の行列は [[cos 2φ, sin 2φ], [sin 2φ, −cos 2φ]]。2φ = 2 angle + 360 k / m 度
                let two_phi = 2.0 * self.angle + 360.0 * k as f64 / m as f64;
                let (c, s) = quarter_or_angle(two_phi);
                v.push(t(c, s, s, 0.0 - c));
            }
        }
        Ok(v)
    }
}

/// n 分の i 周（反時計回り）の (cos, sin)。四分の一周の倍数は正確な値（cos・sin を通らない）。
fn turn(i: i64, n: i64) -> (f64, f64) {
    if 4 * i % n == 0 {
        let q = 4 * i / n;
        (
            if q == 2 { -1.0 } else { 0.0 },
            match q {
                1 => 1.0,
                3 => -1.0,
                _ => 0.0,
            },
        )
    } else {
        let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
        (a.cos(), a.sin())
    }
}

/// 角度（度）の (cos, sin)。90 度の倍数（誤差 1e-9 以内）は正確な 0・±1、それ以外は libm の `cos`・`sin`。
fn quarter_or_angle(degrees: f64) -> (f64, f64) {
    let q = degrees / 90.0;
    if (q - q.round()).abs() < 1e-9 {
        return match (q.round() as i64).rem_euclid(4) {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, -1.0),
        };
    }
    let a = degrees.to_radians();
    (a.cos(), a.sin())
}

/// 中心のまわりの直交変換（C# の CanvasSymmetryTransform）。逆写しは転置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SymmetryTransform {
    cx: f64,
    cy: f64,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}

impl SymmetryTransform {
    /// 点を写す。
    #[inline]
    pub fn map(&self, x: f64, y: f64) -> (f64, f64) {
        let (x, y) = (x - self.cx, y - self.cy);
        (
            self.cx + self.a * x + self.b * y,
            self.cy + self.c * x + self.d * y,
        )
    }
    /// 写した点を元へ戻す（転置）。
    #[inline]
    pub fn inverse(&self, u: f64, v: f64) -> (f64, f64) {
        let (u, v) = (u - self.cx, v - self.cy);
        (
            self.cx + self.a * u + self.c * v,
            self.cy + self.b * u + self.d * v,
        )
    }

    /// 中心と、中心のまわりの 2×2 の係数（行の順: a b / c d）。
    #[doc(hidden)]
    pub fn parts(&self) -> (DVec2, [f64; 4]) {
        (
            DVec2::new(self.cx, self.cy),
            [self.a, self.b, self.c, self.d],
        )
    }

    /// 恒等（写さない）。
    pub(crate) fn identity() -> SymmetryTransform {
        SymmetryTransform {
            cx: 0.0,
            cy: 0.0,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
        }
    }

    /// 恒等（写さない）か。
    pub(crate) fn is_identity(&self) -> bool {
        self.a == 1.0 && self.b == 0.0 && self.c == 0.0 && self.d == 1.0
    }
}
