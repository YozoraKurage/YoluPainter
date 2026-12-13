//! 投影・デカール・形のグラデーションの置き場の決め方（モデルのルートの空間。ルートの位置と向きは原点・回転なしとして、モデルの
//! 空間と同じに扱う）: モデルの外形に合わせる、当たった面にデカールを向ける。Unity 版の `ModelPlacement`・`DecalPlacement`・
//! `DecalFitPlacement` と同じ式。

use pigmentra_core::fill_image::{Placement, Projection, ProjectionMode, Wrap};
use pigmentra_core::generator::{Settings, Shape, Volume};
use pigmentra_core::geometry::{Bounds, CameraView, SurfaceHit};
use pigmentra_core::glam::{Mat3, Quat, Vec2, Vec3};

use crate::view3d::shape_gizmo::{euler_degrees, MAX_SIZE, MIN_SIZE};

/// 落とした画像の長い辺が、見えている高さ（落とした所の奥行きで）のこの割合になる。
pub const DECAL_VIEW_FRACTION: f32 = 0.3;
/// デカールの奥行き（箱の Z）の、長い辺に対する割合（面から手前と奥へ半分ずつ）。
pub const DECAL_DEPTH_FRACTION: f32 = 0.5;
/// 新しい平面（線形）のグラデーションで、高さがこの割合（一番長い辺に対して）より小さい外形は「薄い」として、高さではなく水平の長い辺に沿わせる。
pub const THIN_HEIGHT_FRACTION: f32 = 0.01;

fn size(s: f32) -> f64 {
    f64::from(s.abs() * 1.02).clamp(MIN_SIZE, MAX_SIZE)
}

#[doc(hidden)]
pub fn v3(v: Vec3) -> [f64; 3] {
    [f64::from(v.x), f64::from(v.y), f64::from(v.z)]
}

/// モデルの外形に合わせた置き場: 中心は外形の中心、大きさは外形（トライプラナーと球は最も長い辺の立方体で、画像の縦横比を崩さない）。
/// デカールは `decal_fit` の仕事で、ここへ来たら箱のままにする。
pub fn fit_to_bounds(bounds: &Bounds, mode: ProjectionMode) -> Placement {
    let full = bounds.extents * 2.0;
    let (mut sx, mut sy, mut sz) = (size(full.x), size(full.y), size(full.z));
    if matches!(mode, ProjectionMode::Triplanar | ProjectionMode::Spherical) {
        let side = sx.max(sy).max(sz);
        (sx, sy, sz) = (side, side, side);
    }
    Placement {
        center: v3(bounds.center),
        rotation: [0.0; 3],
        size: [sx, sy, sz],
    }
}

/// 新しく作る塗りつぶしレイヤーの投影: 種類を `mode` にし、置き場があればそれにする（無ければ初めのまま）。デカールは画像を 1 回だけ置く
/// （繰り返さない）。デカールを置く道とメニューが画像・デカールのレイヤーを作る道が、同じ投影を作るための 1 か所。
pub fn new_projection(mode: ProjectionMode, placement: Option<Placement>) -> Projection {
    let mut projection = Projection {
        mode,
        ..Projection::default()
    };
    if mode == ProjectionMode::Decal {
        projection.wrap = Wrap::None;
    }
    if let Some(placement) = placement {
        projection.placement = placement;
    }
    projection
}

/// Unity の `Quaternion.LookRotation(forward, up)`（Z が forward、Y が up に近い向き）。
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    let z = forward.normalize_or_zero();
    let z = if z == Vec3::ZERO { Vec3::Z } else { z };
    let mut x = up.cross(z).normalize_or_zero();
    if x == Vec3::ZERO {
        x = z.any_orthonormal_vector();
    }
    let y = z.cross(x);
    Quat::from_mat3(&Mat3::from_cols(x, y, z))
}

fn rotation_degrees(q: Quat) -> [f64; 3] {
    euler_degrees(q)
}

/// 当たった面に向けたデカールの置き場: 中心は当たった点、−Z の面が面の外を向く（+Z は法線の逆）、+Y は 3D ビューの上を面に写した向き
/// （ビューから見て画像が立つ）。長い辺は見えている高さの `DECAL_VIEW_FRACTION`、短い辺は画像の縦横比、奥行きは長い辺の
/// `DECAL_DEPTH_FRACTION`。`gui` は 3D ビューの表示域の左上からの点、`image` は画像の大きさ。
pub fn decal_at(hit: &SurfaceHit, view: &CameraView, gui: Vec2, image: (u32, u32)) -> Placement {
    let mut normal = hit.normal.normalize_or_zero();
    if normal.length_squared() < 0.5 {
        normal = Vec3::NEG_Z;
    }
    let ray = view.ray(gui);
    let above = view.ray(gui - Vec2::new(0.0, 1.0));
    // 画面の上の向きと、当たった所で見えている高さ（正投影の視線は平行なので、向きでなく始めの点の差と、見える高さそのもの）
    let (up, height) = match view.orthographic_height() {
        Some(height) => (above.origin() - ray.origin(), height),
        None => {
            let top = view.ray(Vec2::new(gui.x, 0.0));
            let bottom = view.ray(Vec2::new(gui.x, view.height));
            let distance = hit.distance.max(1e-4);
            (
                above.direction() - ray.direction(),
                (top.direction().normalize_or_zero() - bottom.direction().normalize_or_zero())
                    .length()
                    * distance,
            )
        }
    };
    let forward = -normal; // +Z は面の中へ
    let mut up = up - forward * up.dot(forward);
    if up.length_squared() < 1e-10 {
        let helper = if forward.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        };
        up = forward.cross(helper);
        up -= forward * up.dot(forward);
    }
    let rotation = rotation_degrees(look_rotation(forward, up.normalize_or_zero()));
    let longest = f64::from(height * DECAL_VIEW_FRACTION).clamp(MIN_SIZE, MAX_SIZE);
    let (w, h) = (f64::from(image.0.max(1)), f64::from(image.1.max(1)));
    let sx = if w >= h { longest } else { longest * w / h };
    let sy = if h >= w { longest } else { longest * h / w };
    Placement {
        center: v3(hit.position),
        rotation,
        size: [
            sx.max(MIN_SIZE),
            sy.max(MIN_SIZE),
            (longest * f64::from(DECAL_DEPTH_FRACTION)).max(MIN_SIZE),
        ],
    }
}

/// デカールをモデルに合わせる: 外形の中心に、3D ビューから見て正面を向け（`forward`・`up` はカメラの向き）、外形の短い辺の半分の大きさ
/// （形の画像の縦横比）、奥行きは外形を突き抜ける長さ。
pub fn decal_fit(bounds: &Bounds, forward: Vec3, up: Vec3, image: Option<(u32, u32)>) -> Placement {
    let full = bounds.extents * 2.0;
    let up = up - forward * up.dot(forward);
    let up = if up.length_squared() < 1e-10 {
        forward.cross(if forward.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        })
    } else {
        up
    };
    let rotation = rotation_degrees(look_rotation(forward, up.normalize_or_zero()));
    let side = f64::from(full.x.min(full.y).min(full.z) * 0.5).max(MIN_SIZE);
    let depth = f64::from(full.length() * 1.02).max(MIN_SIZE);
    let (mut sx, mut sy) = (side, side);
    if let Some((w, h)) = image.filter(|(w, h)| *w > 0 && *h > 0) {
        if w >= h {
            sy = side * f64::from(h) / f64::from(w);
        } else {
            sx = side * f64::from(w) / f64::from(h);
        }
    }
    Placement {
        center: v3(bounds.center),
        rotation,
        size: [sx.max(MIN_SIZE), sy.max(MIN_SIZE), depth.min(MAX_SIZE)],
    }
}

/// 新しい形のグラデーション（形のグラデーションの Generator に、色の階調と置き換えの合成）: モデルがあれば外形の中央に、幅と奥行きは
/// モデルに合わせ、高さは半分の箱で始める（どこに効くかすぐ見えるように。やわらかさ 50 %）。
pub fn new_shape_gradient(bounds: Option<&Bounds>) -> Settings {
    use pigmentra_core::generator::{Blend, Kind, Ramp};
    let mut g = Settings::new(Kind::ShapeGradient);
    g.blend = Blend::Replace;
    g.ramp = Some(Ramp::default());
    if let Some(b) = bounds {
        let full = b.extents * 2.0;
        let clamp = |s: f32| f64::from(s.abs()).clamp(MIN_SIZE, MAX_SIZE);
        g.volume = Volume {
            shape: Shape::Box,
            center: v3(b.center),
            rotation: [0.0; 3],
            size: [
                clamp(full.x * 1.05),
                clamp(full.y * 0.5),
                clamp(full.z * 1.05),
            ],
            falloff: 0.5,
        };
    }
    g
}

/// 形を選んで作る新しいグラデーションデカール（新規塗りつぶしレイヤーのメニュー）。ランプと置き換えの合成は `new_shape_gradient` と
/// 同じで、置き場は形ごとにモデルの外形から決める（モデルが無ければ形の既定の置き場）:
/// ボックスは `new_shape_gradient` のまま、球は外形の中央に一番長い辺の 4 分の 3 の直径（どこに効くかすぐ見えるように）、
/// 平面（線形）は外形の中央で、下の端が 0・上の端が 1 になる幅（モデルの高さ）。高さが一番長い辺の `THIN_HEIGHT_FRACTION` 未満の外形
/// （地面のような平らなモデル）では、高さに沿うと面の値が 0.5 のまま分かれないので、平面を横へ回して、水平の長い方の辺に沿わせる
/// （長いのが X なら Z のまわりに −90°、Z なら X のまわりに 90°。平面の局所の Y がその軸を向く）。
pub fn new_shape_gradient_of(shape: Shape, bounds: Option<&Bounds>) -> Settings {
    let mut g = new_shape_gradient(bounds);
    g.volume.shape = shape;
    let Some(b) = bounds else {
        return g;
    };
    let full = b.extents * 2.0;
    let clamp = |s: f32| f64::from(s.abs()).clamp(MIN_SIZE, MAX_SIZE);
    match shape {
        Shape::Box => {}
        Shape::Sphere => {
            let diameter = clamp(full.x.abs().max(full.y.abs()).max(full.z.abs()) * 0.75);
            g.volume.size = [diameter; 3];
        }
        Shape::Plane => {
            let longest = full.x.abs().max(full.y.abs()).max(full.z.abs());
            if full.y.abs() < longest * THIN_HEIGHT_FRACTION {
                if full.x.abs() >= full.z.abs() {
                    // 局所の Y = ワールドの X。局所の X・Z は、ワールドの Y（薄い）ではなく短い水平の辺で見せる
                    g.volume.rotation = [0.0, 0.0, -90.0];
                    let lateral = clamp(full.z * 1.05);
                    g.volume.size = [lateral, clamp(full.x), lateral];
                } else {
                    // 局所の Y = ワールドの Z
                    g.volume.rotation = [90.0, 0.0, 0.0];
                    let lateral = clamp(full.x * 1.05);
                    g.volume.size = [lateral, clamp(full.z), lateral];
                }
            } else {
                g.volume.size = [clamp(full.x * 1.05), clamp(full.y), clamp(full.z * 1.05)];
            }
        }
    }
    g
}
