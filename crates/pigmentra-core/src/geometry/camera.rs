//! 3D ビューのカメラ（Unity 版の IsolatedModelPreview のカメラと操作）: 注視点のまわりを回る（yaw・pitch は度、Unity の
//! `Quaternion.Euler(pitch, yaw, 0)`）、縦の画角 30°、注視点からの距離。左手系（Unity と同じ。前は +Z、上は +Y）。
//!
//! 画面の点からのレイ・画面への写し・世界の半径の画面での大きさ（ブラシのカーソルとストロークの間隔）、wgpu の描画の行列（深度 0〜1）
//! を同じカメラから出す。
//!
//! 投影は透視か正投影（[`Projection`]）。投影で変わる式（レイ・写し・半径・点から見る人への向き・見えるかを確かめる視線・奥行き）は
//! [`CameraView`] の関数にまとめ、呼び手は投影を見ずにそれを使う。透視の式は正投影を入れる前と同じ（同じ値・同じビット）。

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use super::unity::{Bounds, Ray};

/// 縦の画角（度。Unity 版と同じ）。
pub const FIELD_OF_VIEW: f32 = 30.0;

/// 既定の yaw（度）。カメラは `target - rotation * Z * distance` の位置から +Z 方向を向くので、yaw 0° は -Z 側（モデルの背中）から見る。
/// モデルは Unity の流儀で +Z を向くため、前（+Z 側）から見るには 180° 回す。斜めに振る 25° はそのまま足して、背中から見ていた
/// ときと同じ角度のまま向きだけを前へ移す。
pub const DEFAULT_YAW: f32 = 180.0 + 25.0;
/// 既定の pitch（度。わずかに見下ろす）。
pub const DEFAULT_PITCH: f32 = 10.0;

/// 回すときの、画面の点 1 つあたりの角度（度。Unity 版と同じ）。
pub const ORBIT_DEGREES_PER_POINT: f32 = 0.35;

/// 軸に沿った視点（正面・背面・右・左・上・下）。モデルは Unity の流儀で +Z を向き、+Y が上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisView {
    /// 前（+Z 側）から見る。
    Front,
    /// 背中（-Z 側）から見る。
    Back,
    /// モデルの右（+X 側）から見る。
    Right,
    /// モデルの左（-X 側）から見る。
    Left,
    /// 真上（+Y 側）から見下ろす。
    Top,
    /// 真下（-Y 側）から見上げる。
    Bottom,
}

impl AxisView {
    pub const ALL: [AxisView; 6] = [
        Self::Front,
        Self::Back,
        Self::Right,
        Self::Left,
        Self::Top,
        Self::Bottom,
    ];

    /// この視点の (yaw, pitch)（度）。上・下は pitch ±90°（`orbit` は ±89° までなので、スナップ回転で切り替えるときだけここへ来る）で、
    /// yaw は 180°（画面の上がモデルの背中側）。
    pub fn orientation(self) -> (f32, f32) {
        match self {
            Self::Front => (180.0, 0.0),
            Self::Back => (0.0, 0.0),
            Self::Right => (-90.0, 0.0),
            Self::Left => (90.0, 0.0),
            Self::Top => (180.0, 90.0),
            Self::Bottom => (180.0, -90.0),
        }
    }

    /// カメラの前の向き（見ている向き）。
    #[doc(hidden)]
    pub fn forward(self) -> Vec3 {
        let (yaw, pitch) = self.orientation();
        orientation_rotation(yaw, pitch) * Vec3::Z
    }

    /// この視点のカメラがいる側の軸の向き（世界の単位の向き。右は +X、上は +Y、正面は +Z）。
    pub fn side(self) -> Vec3 {
        match self {
            Self::Front => Vec3::Z,
            Self::Back => Vec3::NEG_Z,
            Self::Right => Vec3::X,
            Self::Left => Vec3::NEG_X,
            Self::Top => Vec3::Y,
            Self::Bottom => Vec3::NEG_Y,
        }
    }
}

/// 見ている向きが軸の視点とそろっているとみなす cos（約 0.26°。スナップ回転・軸の視点の選びの後の向きはこの中に入る）。
const ALIGNED_COS: f32 = 0.99999;

/// 見ている向きが軸の視点にそろっていれば、その視点（スナップ回転で切り替えた・軸の視点を選んだ後の向き。回して外れたら None）。
pub fn aligned_axis_view(yaw: f32, pitch: f32) -> Option<AxisView> {
    let forward = orientation_rotation(yaw, pitch) * Vec3::Z;
    AxisView::ALL
        .into_iter()
        .find(|view| forward.dot(view.forward()) > ALIGNED_COS)
}

/// 投影の種類。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Projection {
    /// 透視（縦の画角 [`FIELD_OF_VIEW`]）。
    #[default]
    Perspective,
    /// 正投影。`height` は表示域の縦に見える世界の長さ（モデルの単位、0 より大きい）。
    Orthographic { height: f32 },
}

impl Projection {
    pub fn is_orthographic(self) -> bool {
        matches!(self, Self::Orthographic { .. })
    }
}

/// 透視で、カメラから距離 distance の所に縦に見える世界の長さ（2 × 距離 × tan(画角/2)）。透視と正投影を切り替えるとき、注視点の所の
/// 画面の大きさを変えない正投影の高さ。
pub fn visible_height(distance: f32) -> f32 {
    2.0 * distance * (FIELD_OF_VIEW * 0.5).to_radians().tan()
}

/// 正投影の拡縮の範囲（透視の距離の範囲 [半径 × 0.05, 半径 × 100] で見える高さ）。回す中心のまわりで切り替えた高さはこの外にも
/// なるので、今の高さが外なら外の側の端を今の高さにする（動かした向きにだけ制限をかける。範囲の外から 1 目盛り寄って、逆に引いた
/// 絵にならない）。
fn orthographic_zoom_range(model_radius: f32, height: f32) -> (f32, f32) {
    (
        visible_height(model_radius * 0.05).min(height),
        visible_height(model_radius * 100.0).max(height),
    )
}

/// 見る人（遮蔽のレイと面の向きの元）: 透視はカメラの位置の 1 点、正投影は前の向きに平行な視線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viewer {
    /// カメラの位置から放射状に見る。
    Point(Vec3),
    /// 前の向き `forward`（単位）に平行に見る。視線は前の向きの上の位置 `near`（世界の点 p の位置は p · forward）の面から始まる。
    Parallel { forward: Vec3, near: f32 },
}

impl From<Vec3> for Viewer {
    fn from(camera: Vec3) -> Viewer {
        Viewer::Point(camera)
    }
}

impl Viewer {
    pub fn is_finite(&self) -> bool {
        match *self {
            Viewer::Point(p) => p.is_finite(),
            Viewer::Parallel { forward, near } => forward.is_finite() && near.is_finite(),
        }
    }

    /// 世界の点から見る人への向き（透視はカメラの位置への差で、長さは距離。正投影は前の逆の単位の向き）。面の表裏・手前の半分の判定に使う。
    pub fn to_viewer(&self, world: Vec3) -> Vec3 {
        match *self {
            Viewer::Point(p) => p - world,
            Viewer::Parallel { forward, .. } => -forward,
        }
    }

    /// 見る人から世界の点までの視線（透視はカメラの位置から、正投影は点を通る視線と近い面の交わりから）。
    pub fn sight(&self, world: Vec3) -> Sight {
        match *self {
            Viewer::Point(p) => {
                let to = world - p;
                Sight {
                    origin: p,
                    to,
                    distance: to.length(),
                }
            }
            Viewer::Parallel { forward, near } => {
                let distance = world.dot(forward) - near;
                Sight {
                    origin: world - forward * distance,
                    to: forward * distance,
                    distance,
                }
            }
        }
    }
}

/// 見る人から世界の点までの視線（[`CameraView::sight`]）。点が見る人の所・近い面より手前なら、`distance` は 0 以下。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// 始め。
    pub origin: Vec3,
    /// 始めから点への向き（長さは `distance`）。
    pub to: Vec3,
    pub distance: f32,
}

impl Sight {
    /// 始めから点へ向かうレイ。
    pub fn ray(&self) -> Ray {
        Ray::new(self.origin, self.to)
    }
}

fn orientation_rotation(yaw: f32, pitch: f32) -> Quat {
    Quat::from_euler(
        glam::EulerRot::YXZ,
        yaw.to_radians(),
        pitch.to_radians(),
        0.0,
    )
}

/// 回したあとの (yaw, pitch)（`orbit` と同じ動き。pitch は ±89° まで。今の pitch がそれを越えている（上・下の視点へ切り替えて ±90°）ときは、
/// その値まで止めを広げる: 真上・真下から回し始めても、最初に 1° はねない）。
pub fn orbited(yaw: f32, pitch: f32, dx_points: f32, dy_points: f32) -> (f32, f32) {
    let limit = pitch.abs().clamp(89.0, 90.0);
    (
        yaw + dx_points * ORBIT_DEGREES_PER_POINT,
        (pitch + dy_points * ORBIT_DEGREES_PER_POINT).clamp(-limit, limit),
    )
}

/// スナップ回転のドラッグの向き（画面で動かした向き）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flick {
    /// 右へ（`orbited` の dx が正。yaw が増える）。
    Right,
    /// 左へ（dx が負）。
    Left,
    /// 下へ（dy が正。pitch が増え、上の視点の側へ回る）。
    Down,
    /// 上へ（dy が負。下の視点の側へ回る）。
    Up,
}

/// 向きにいちばん近い軸の視点（角度の近さだけで選び、範囲は見ない。同じ近さなら `AxisView::ALL` の先のもの）。
#[doc(hidden)]
pub fn closest_axis_view(yaw: f32, pitch: f32) -> AxisView {
    let forward = orientation_rotation(yaw, pitch) * Vec3::Z;
    let nearness = |view: AxisView| forward.dot(view.forward());
    AxisView::ALL
        .into_iter()
        .min_by(|a, b| nearness(*b).total_cmp(&nearness(*a)))
        .unwrap_or(AxisView::Front)
}

/// 今の向きに（範囲を見ずに）いちばん近い軸の視点を「今の視点」とみなし、`flick` の向きにある隣の軸の視点の向きにする。
/// yaw は回した数（360° の何周か）を保つ。
///
/// - 横の視点（正面・背面・右・左）: 右・左へは yaw を 90° 動かした隣の横の視点（`orbited` の dx と同じ向き）。下・上へは pitch を
///   +90°・-90° 動かした上・下の視点（`orbited` の dy と同じ向き。画面の向きは、yaw をそのまま 90° の倍数に）。
/// - 上・下の視点: 右・左へは、同じ画面の向きの横の視点から見た隣の横の視点（つかんで動かす決まり（右へ動かすと画面の左側が見える）なので、
///   ドラッグと反対の側にカメラのある視点）。画面の下・上へは、来た向きなら
///   同じ yaw の横の視点へ戻り、そのまま先へなら画面を起こしたまま反対側の横の視点（yaw を 180° 回す）へ回り込む。
pub fn flicked_orientation(yaw: f32, pitch: f32, flick: Flick) -> (f32, f32) {
    let view = closest_axis_view(yaw, pitch);
    let (axis_yaw, _) = view.orientation();
    let base = match view {
        AxisView::Top | AxisView::Bottom => (yaw / 90.0).round() * 90.0,
        _ => axis_yaw + 360.0 * ((yaw - axis_yaw) / 360.0).round(),
    };
    match (flick, view) {
        (Flick::Right, _) => (base + 90.0, 0.0),
        (Flick::Left, _) => (base - 90.0, 0.0),
        (Flick::Down, AxisView::Top) | (Flick::Up, AxisView::Bottom) => (base + 180.0, 0.0),
        (Flick::Up, AxisView::Top) | (Flick::Down, AxisView::Bottom) => (base, 0.0),
        (Flick::Down, _) => (base, 90.0),
        (Flick::Up, _) => (base, -90.0),
    }
}

/// 注視点のまわりを回るカメラ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// 度。
    pub yaw: f32,
    /// 度（`orbit` は −89〜89。スナップ回転で上・下の視点へ切り替えたときだけ ±90）。
    pub pitch: f32,
    pub distance: f32,
    /// モデルの半径（寄る範囲・近い面と遠い面の目安）。
    pub model_radius: f32,
    /// 投影。正投影でも `distance` はカメラの位置（光・陰の視線）と近い面・遠い面に使い、拡縮は見える高さだけを変える。
    pub projection: Projection,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        OrbitCamera {
            target: Vec3::ZERO,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            distance: 3.0,
            model_radius: 1.0,
            projection: Projection::Perspective,
        }
    }
}

impl OrbitCamera {
    /// モデル全体が入る位置（Unity 版の FrameModel と同じ斜めの角度（yaw 25°・pitch 10°）で、モデルの前（+Z 側）から中心を見る。
    /// 距離は半径 / sin 15° × 1.15）。開いた直後・モデルを替えたとき・「全体を表示」が同じ向きになる。
    pub fn framing(bounds: &Bounds) -> OrbitCamera {
        let radius = super::unity::fmax(0.0001, super::unity::magnitude(bounds.extents));
        OrbitCamera {
            target: bounds.center,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            distance: radius / (15.0f32).to_radians().sin() * 1.15,
            model_radius: radius,
            projection: Projection::Perspective,
        }
    }

    pub fn is_orthographic(&self) -> bool {
        self.projection.is_orthographic()
    }

    /// 注視点の所に縦に見える世界の長さ（正投影は見える高さ、透視は距離から）。
    pub fn height_at_target(&self) -> f32 {
        match self.projection {
            Projection::Perspective => visible_height(self.distance),
            Projection::Orthographic { height } => height,
        }
    }

    /// 透視と正投影を切り替える（注視点の所の画面の大きさは変えない: 正投影の見える高さは [`visible_height`] の距離から。透視へ戻すときは、
    /// その高さに見える距離へ（寄る・引く範囲に収める））。同じ投影なら何もしない。
    pub fn set_orthographic(&mut self, on: bool) {
        self.set_orthographic_about(on, self.target);
    }

    /// 透視と正投影を切り替え、点 pivot の画面の位置と大きさを変えない（回す中心の点。正投影の見える高さは、pivot の奥行きの透視で
    /// 見える高さ。透視へ戻すときは、その高さに見える奥行きまでカメラを前後に動かす（注視点はそのまま。距離を寄る・引く範囲に収めた
    /// ときは大きさが少し変わる））。pivot がカメラの前に無ければ注視点で。同じ投影なら何もしない。
    pub fn set_orthographic_about(&mut self, on: bool, pivot: Vec3) {
        // pivot の奥行きと注視点の奥行きの差（カメラの前の向きに測る）
        let along = (pivot - self.target).dot(self.rotation() * Vec3::Z);
        let along = if along.is_finite() && self.distance + along > self.distance * 0.01 {
            along
        } else {
            0.0
        };
        match (on, self.projection) {
            (true, Projection::Perspective) => {
                self.projection = Projection::Orthographic {
                    height: visible_height(self.distance + along),
                };
            }
            (false, Projection::Orthographic { height }) => {
                let r = self.model_radius;
                let distance = height / visible_height(1.0) - along;
                if distance.is_finite() {
                    self.distance = distance.clamp(r * 0.05, r * 100.0);
                }
                self.projection = Projection::Perspective;
            }
            _ => {}
        }
    }

    /// 向き（`Quaternion.Euler(pitch, yaw, 0)`: Z、X、Y の順に回す）。
    pub fn rotation(&self) -> Quat {
        orientation_rotation(self.yaw, self.pitch)
    }

    pub fn position(&self) -> Vec3 {
        self.target - self.rotation() * Vec3::Z * self.distance
    }

    /// 回す（Unity 版: 画面の点 1 つで 0.35°。下へドラッグすると上から見下ろす）。
    pub fn orbit(&mut self, dx_points: f32, dy_points: f32) {
        (self.yaw, self.pitch) = orbited(self.yaw, self.pitch, dx_points, dy_points);
    }

    /// 向きを (yaw, pitch) にする（pitch は ±90° まで）。`pivot` の画面上の位置は変えない（`orbit_about` と同じ置き方）。
    pub fn set_orientation_about(&mut self, pivot: Vec3, yaw: f32, pitch: f32) {
        let before = self.rotation();
        self.yaw = yaw;
        self.pitch = pitch.clamp(-90.0, 90.0);
        self.target = pivot + (self.rotation() * before.inverse()) * (self.target - pivot);
    }

    /// 注視点とカメラを一緒に動かす（距離は変えない）。`local` はカメラの (右, 上, 前) の向きの移動量（モデルの単位）。正投影では前後に
    /// 動いても絵の大きさが変わらず、近い面だけがモデルへ入って急に切れるので、前後の分は寄る・引く（注視点の所の物が透視でその分
    /// 近づいた・離れたのと同じ倍率で見える高さを変える）にし、カメラは動かさない。
    pub fn fly(&mut self, local: Vec3) {
        if let Projection::Orthographic { height } = &mut self.projection {
            let (lo, hi) = orthographic_zoom_range(self.model_radius, *height);
            *height = (*height * (-local.z / self.distance).exp()).clamp(lo, hi);
            self.target += self.rotation() * Vec3::new(local.x, local.y, 0.0);
            return;
        }
        self.target += self.rotation() * local;
    }

    /// パン（ポインタの下の注視点の面が指についてくる。view_height は表示域の高さの点）。正投影は見える高さから。
    pub fn pan(&mut self, dx_points: f32, dy_points: f32, view_height: f32) {
        let units = match self.projection {
            Projection::Perspective => {
                2.0 * self.distance * (FIELD_OF_VIEW * 0.5).to_radians().tan()
                    / view_height.max(1.0)
            }
            Projection::Orthographic { height } => height / view_height.max(1.0),
        };
        self.target += self.rotation() * Vec3::new(-dx_points * units, dy_points * units, 0.0);
    }

    /// 寄る・引く（notches はホイールの目盛り、正で寄る。1 目盛りで約 1.2 倍。Unity 版の exp(0.06 × 3)）。正投影は見える高さを変え
    /// （範囲は透視の距離の範囲で見える高さ）、カメラの位置は動かさない。
    pub fn zoom(&mut self, notches: f32) {
        let r = self.model_radius;
        match &mut self.projection {
            Projection::Perspective => {
                self.distance =
                    (self.distance * (-notches * 0.18).exp()).clamp(r * 0.05, r * 100.0);
            }
            Projection::Orthographic { height } => {
                let (lo, hi) = orthographic_zoom_range(r, *height);
                *height = (*height * (-notches * 0.18).exp()).clamp(lo, hi);
            }
        }
    }

    /// 任意の点のまわりを回す。その点の画面上の位置は変えない。
    pub fn orbit_about(&mut self, pivot: Vec3, dx_points: f32, dy_points: f32) {
        let before = self.rotation();
        self.orbit(dx_points, dy_points);
        self.target = pivot + (self.rotation() * before.inverse()) * (self.target - pivot);
    }

    /// 押した点の奥行きに合わせてパンする（奥行きは視線方向の距離）。正投影は奥行きによらない（[`OrbitCamera::pan`] と同じ）。
    pub fn pan_at_depth(&mut self, dx_points: f32, dy_points: f32, view_height: f32, depth: f32) {
        if self.is_orthographic() {
            self.pan(dx_points, dy_points, view_height);
            return;
        }
        let units = 2.0 * depth * (FIELD_OF_VIEW * 0.5).to_radians().tan() / view_height.max(1.0);
        self.target += self.rotation() * Vec3::new(-dx_points * units, dy_points * units, 0.0);
    }

    /// 点へ寄る。その点と同じレイの画面位置を保ち、従来の距離制限を使う。正投影は見える高さを変え、注視点を画面の上で点の方へ
    /// 寄せる（奥行きは変えない: カメラの位置と近い面・遠い面を動かさない）。
    pub fn zoom_towards(&mut self, point: Vec3, notches: f32) {
        if let Projection::Orthographic { height } = self.projection {
            self.zoom(notches);
            let ratio = self.height_at_target() / height;
            let forward = self.rotation() * Vec3::Z;
            let d = (point - self.target) * (1.0 - ratio);
            self.target += d - forward * d.dot(forward);
            return;
        }
        let distance = self.distance;
        self.zoom(notches);
        let ratio = self.distance / distance;
        self.target += (point - self.target) * (1.0 - ratio);
    }

    /// 今の向きを保ち、縦横の狭い方にも境界球が入る距離へ移る。モデル全体の半径は保つ。
    pub fn frame_bounds(&mut self, bounds: &Bounds, width: f32, height: f32) {
        let tan =
            (FIELD_OF_VIEW * 0.5).to_radians().tan() * (width.max(1.0) / height.max(1.0)).min(1.0);
        let radius = bounds.extents.length().max(0.0001);
        self.target = bounds.center;
        self.distance = (radius / tan.atan().sin() * 1.15).max(self.model_radius * 0.05);
        // 正投影は、その距離の透視と同じ大きさに見える高さ（境界球は透視より余裕をもって入る）
        if let Projection::Orthographic { height } = &mut self.projection {
            *height = visible_height(self.distance);
        }
    }

    /// この大きさ（物理の画素）の表示域で見たときのカメラ。
    pub fn view(&self, width: f32, height: f32) -> CameraView {
        let rotation = self.rotation();
        let near = 0.00001f32.max((self.distance * 0.02).min(self.model_radius * 0.01));
        let (near, projection) = match self.projection {
            Projection::Perspective => (near, Projection::Perspective),
            Projection::Orthographic { height } => {
                // 平行な視線は、カメラの位置の後ろの物も写せる。透視で寄ったまま切り替えてカメラがモデルの中にいても、注視点のまわり
                // （モデルの半径の 2 倍まで）を近い面で切らないよう、近い面をカメラの後ろへ下げる
                let height = if height.is_finite() && height > 0.0 {
                    height
                } else {
                    visible_height(self.distance)
                };
                (
                    near.min(self.distance - self.model_radius * 2.0),
                    Projection::Orthographic { height },
                )
            }
        };
        let far = (self.distance + self.model_radius * 20.0).max(near + 1.0);
        CameraView {
            position: self.position(),
            rotation,
            forward: rotation * Vec3::Z,
            near,
            far,
            width: width.max(1.0),
            height: height.max(1.0),
            projection,
        }
    }
}

/// ある大きさの表示域で見たカメラ（ストロークの間は固定して使う）。画面の座標は表示域の左上が原点、下が +y。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraView {
    pub position: Vec3,
    pub rotation: Quat,
    pub forward: Vec3,
    pub near: f32,
    pub far: f32,
    pub width: f32,
    pub height: f32,
    /// 投影（正投影なら見える高さ）。正投影の `near` は負（カメラの位置の後ろ）にもなる。
    pub projection: Projection,
}

impl CameraView {
    fn tan_half(&self) -> f32 {
        (FIELD_OF_VIEW * 0.5).to_radians().tan()
    }

    pub fn aspect(&self) -> f32 {
        self.width / self.height
    }

    pub fn is_orthographic(&self) -> bool {
        self.projection.is_orthographic()
    }

    /// 正投影の見える高さ（世界）。透視なら None。
    pub fn orthographic_height(&self) -> Option<f32> {
        match self.projection {
            Projection::Perspective => None,
            Projection::Orthographic { height } => Some(height),
        }
    }

    /// 正投影の、横と縦の見える長さの半分（世界）。透視なら None。
    fn half_extent(&self) -> Option<Vec2> {
        match self.projection {
            Projection::Perspective => None,
            Projection::Orthographic { height } => {
                Some(Vec2::new(height * 0.5 * self.aspect(), height * 0.5))
            }
        }
    }

    /// 世界 → 切り取りの行列（wgpu 向け。左手系、深度 0〜1）。
    pub fn view_projection(&self) -> Mat4 {
        let up = self.rotation * Vec3::Y;
        let view = glam::camera::lh::view::look_to_mat4(self.position, self.forward, up);
        // wgpu の切り取りの空間は D3D と同じ（y が上、深度 0〜1）
        let proj = match self.half_extent() {
            None => glam::camera::lh::proj::directx::perspective(
                FIELD_OF_VIEW.to_radians(),
                self.aspect(),
                self.near,
                self.far,
            ),
            Some(h) => glam::camera::lh::proj::directx::orthographic(
                -h.x, h.x, -h.y, h.y, self.near, self.far,
            ),
        };
        proj * view
    }

    /// 画面の点を通るレイ（始点は近い面の上。Unity の ViewportPointToRay と同じ考え方）。正投影は前の向きに平行。
    pub fn ray(&self, screen: Vec2) -> Ray {
        let vx = screen.x / self.width * 2.0 - 1.0;
        let vy = 1.0 - screen.y / self.height * 2.0;
        if let Some(h) = self.half_extent() {
            let origin = self.position + self.rotation * Vec3::new(vx * h.x, vy * h.y, self.near);
            return Ray::new(origin, self.forward);
        }
        let t = self.tan_half();
        let local = Vec3::new(vx * t * self.aspect(), vy * t, 1.0) * self.near;
        let origin = self.position + self.rotation * local;
        Ray::new(origin, origin - self.position)
    }

    /// 世界の点の奥行き（カメラの位置から前の向きに測った長さ）。
    pub fn depth(&self, world: Vec3) -> f32 {
        (world - self.position).dot(self.forward)
    }

    /// 見る人（遮蔽のレイと面の向きの元。透視はカメラの位置、正投影は近い面から前の向きに平行な視線）。
    pub fn viewer(&self) -> Viewer {
        match self.projection {
            Projection::Perspective => Viewer::Point(self.position),
            Projection::Orthographic { .. } => Viewer::Parallel {
                forward: self.forward,
                near: self.position.dot(self.forward) + self.near,
            },
        }
    }

    /// 世界の点から見る人への向き（透視はカメラの位置への差で、長さは距離。正投影は前の逆の単位の向き）。
    pub fn to_viewer(&self, world: Vec3) -> Vec3 {
        match self.projection {
            Projection::Perspective => self.position - world,
            Projection::Orthographic { .. } => -self.forward,
        }
    }

    /// 見る人から世界の点までの視線（遮蔽を確かめるレイ。透視はカメラの位置から、正投影は点を通る視線と近い面の交わりから）。
    pub fn sight(&self, world: Vec3) -> Sight {
        match self.projection {
            Projection::Perspective => Viewer::Point(self.position).sight(world),
            Projection::Orthographic { .. } => {
                let distance = self.depth(world) - self.near;
                Sight {
                    origin: world - self.forward * distance,
                    to: self.forward * distance,
                    distance,
                }
            }
        }
    }

    /// 画面の点を通る視線の上で、奥行き depth の点（面に当たらない所を、注視点と同じ奥行きの面へ落とす）。
    pub fn point_at_depth(&self, screen: Vec2, depth: f32) -> Vec3 {
        let ray = self.ray(screen);
        match self.projection {
            Projection::Perspective => {
                self.position + ray.direction() * (depth / ray.direction().dot(self.forward))
            }
            Projection::Orthographic { .. } => ray.origin() + self.forward * (depth - self.near),
        }
    }

    /// 世界の点が画面のどこに見えるか（透視でカメラの後ろなら None。正投影は近い面より手前なら None: 描かれずに切れる所に印を
    /// 出さない）。
    pub fn to_screen(&self, world: Vec3) -> Option<Vec2> {
        if self.is_orthographic() && self.depth(world) < self.near {
            return None;
        }
        let clip = self.view_projection() * Vec4::new(world.x, world.y, world.z, 1.0);
        if clip.w <= 1e-12 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(Vec2::new(
            (ndc.x + 1.0) * 0.5 * self.width,
            (1.0 - ndc.y) * 0.5 * self.height,
        ))
    }

    /// 世界の点の所での半径（モデルの単位）が画面で何画素か（Unity 版の WorldRadiusToGuiPoints。近い面より手前なら 0）。正投影は
    /// 奥行きによらない。
    pub fn world_radius_to_screen(&self, world: Vec3, radius: f32) -> f32 {
        if radius <= 0.0 {
            return 0.0;
        }
        let depth = self.depth(world);
        if depth <= self.near {
            return 0.0;
        }
        match self.projection {
            Projection::Perspective => radius * self.height / (2.0 * depth * self.tan_half()),
            Projection::Orthographic { height } => radius * self.height / height,
        }
    }
}
