//! 1 つのテクスチャセットが複数のマテリアルを持つとき、3D ビューはその全部の面を今のセットとして扱う: 1 本のストロークで組の面の
//! どれにも描け、組に無いマテリアルの面には描かない。スポイト・範囲のツールも組の面を今のセットの面として読む。
use crate::common;
use crate::common::drive::{Drive, DriveApp};

use common::*;
use egui::Pos2;
use egui_kittest::Harness;
use pigmentra_app::engine::{Channel, LayerId};
use pigmentra_app::newproject::{DraftOp, NpAction};
use pigmentra_app::pathtool::PathAction;
use pigmentra_app::state::{Action, Tool};
use pigmentra_app::view3d::ViewId;
use pigmentra_app::PigmentraApp;
use pigmentra_core::geometry::{MaterialSet, OrbitCamera};
use pigmentra_core::glam::Vec3;
use pigmentra_core::paths::PathSymmetry;
use pigmentra_protocol::{MaterialInfo, MaterialKey, MeshData, Model, Submesh};

const SIZE: u32 = 96;

/// 3 枚の板（左から M0・M1・M2。板 i の UV は横の 3 分の 1 ずつ、i 番目の列）。
fn three_quads() -> Model {
    let materials = (0..3)
        .map(|i| MaterialInfo {
            key: MaterialKey::Material {
                name: format!("M{i}"),
                asset: None,
            },
            shader: "Standard".into(),
            textures: vec![],
            routes: vec![],
        })
        .collect();
    let meshes = (0..3)
        .map(|i| {
            let x = (i as f32 - 1.0) * 1.3;
            let (u0, u1) = (i as f32 / 3.0, (i + 1) as f32 / 3.0);
            MeshData {
                key: format!("{i}"),
                name: format!("板{i}"),
                skinned: false,
                positions: vec![
                    [x - 0.5, -0.5, 0.0],
                    [x + 0.5, -0.5, 0.0],
                    [x - 0.5, 0.5, 0.0],
                    [x + 0.5, 0.5, 0.0],
                ],
                normals: vec![],
                uv0: vec![[u0, 0.0], [u1, 0.0], [u0, 1.0], [u1, 1.0]],
                submeshes: vec![Submesh {
                    material: i,
                    indices: vec![0, 2, 1, 2, 3, 1],
                }],
            }
        })
        .collect();
    Model {
        generation: 1,
        name: "板".into(),
        materials,
        meshes,
    }
}

/// 3 枚の板を 3D に出し、M1 のマテリアルを M0 のセットへ移す（セット 0 = M0・M1、セット 1 = M2）。
fn merged() -> Harness<'static, PigmentraApp> {
    let mut h = app(1474.0, 700.0, SIZE);
    click_tab(&mut h, pigmentra_app::Tab::View3d);
    move_to(&h, egui::pos2(1.0, 1.0));
    h.run();
    let (_, loaded) = h.app_mut().receive_link_model(&three_quads());
    loaded.unwrap();
    h.run();
    h.view3d_mut().view.camera = OrbitCamera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        distance: 6.0,
        model_radius: 1.0,
        ..Default::default()
    };
    assert_eq!(h.sets().len(), 3);
    // プロジェクト設定で M1 を M0 のセットへ移し、マテリアルの無くなった行を消す
    np(&mut h, NpAction::OpenConfigure);
    np(&mut h, NpAction::Draft(0, DraftOp::Material(1, true)));
    np(&mut h, NpAction::Draft(1, DraftOp::Remove));
    np(&mut h, NpAction::Submit);
    np(&mut h, NpAction::ConfirmApply);
    h.run();
    assert_eq!(h.sets().get(0).unwrap().bound, [0, 1]);
    assert_eq!(h.sets().get(1).unwrap().bound, [2]);
    assert_eq!(h.sets().current_index(), 0);
    assert_eq!(h.view3d().material, MaterialSet::new([0, 1]));
    h
}

fn np(h: &mut Harness<'_, PigmentraApp>, action: NpAction) {
    h.act(Action::Project(action));
    h.run();
}

fn view_rect(h: &Harness<'_, PigmentraApp>) -> egui::Rect {
    h.view3d_rect_of(ViewId::FIRST).unwrap()
}

fn screen_of(h: &Harness<'_, PigmentraApp>, world: Vec3) -> Pos2 {
    let area = view_rect(h);
    let view = h.view3d().view.camera.view(area.width(), area.height());
    let p = view.to_screen(world).expect("カメラの前");
    area.min + egui::vec2(p.x, p.y)
}

/// レイヤー自身の Color の画素に、UV の列 `column`（3 分の 1）の縁から離れた所で描いた画素があるか。
fn layer_has_column(h: &Harness<'_, PigmentraApp>, layer: LayerId, column: u32) -> bool {
    let l = h.doc().layer(layer).expect("パスのレイヤー");
    let (y, margin) = (SIZE / 2, 6);
    (column * SIZE / 3 + margin..(column + 1) * SIZE / 3 - margin)
        .any(|x| l.pixel(Channel::Color, x, y).is_ok_and(|p| p.a > 0))
}

#[test]
fn a_mirrored_3d_path_reaches_the_other_material_of_the_set_when_drawn_redrawn_and_rebound() {
    let mut h = merged();
    h.act(Action::SelectTool(Tool::Path));
    h.run();
    // M1 の板（中心 x = 0）の上の 2 点。x = −0.65 の面で映すと、M0 の板（中心 x = −1.3）の上へ落ちる
    h.path_mut().next_style.symmetry = PathSymmetry::Mirror {
        point: Vec3::new(-0.65, 0.0, 0.0),
        normal: Vec3::X,
    };
    let at = screen_of(&h, Vec3::new(0.15, -0.2, 0.0));
    click(&mut h, at);
    let layer = h.selected_layer().expect("パスのレイヤー");
    // 新しいレイヤーに描く道（最初の点）
    assert!(layer_has_column(&h, layer, 1), "元の点（M1）");
    assert!(
        layer_has_column(&h, layer, 0),
        "映した先（組のもう 1 つのマテリアル M0）: {}",
        h.message()
    );
    let at = screen_of(&h, Vec3::new(0.35, 0.2, 0.0));
    click(&mut h, at);
    assert!(layer_has_column(&h, layer, 0) && layer_has_column(&h, layer, 1));
    // 一覧の描き直しの道
    h.act(Action::Path(PathAction::Reverse));
    h.run();
    assert!(layer_has_column(&h, layer, 1));
    assert!(
        layer_has_column(&h, layer, 0),
        "描き直しても M0 へ映る: {}",
        h.message()
    );
    // モデルの差し替えの描き直しの道（V を反転した新しいモデルで、モデルの指紋が替わる）
    let mut flipped = three_quads();
    flipped.generation = 2;
    for mesh in &mut flipped.meshes {
        for uv in &mut mesh.uv0 {
            uv[1] = 1.0 - uv[1];
        }
    }
    let (_, loaded) = h.app_mut().receive_link_model(&flipped);
    loaded.unwrap();
    h.run();
    assert!(layer_has_column(&h, layer, 1));
    assert!(
        layer_has_column(&h, layer, 0),
        "モデルを替えて描き直しても M0 へ映る: {}",
        h.message()
    );
}
