//! ベイクの入力: 3D ビューのモデル（受けたままの形。ポーズを付けていればその姿勢の静的な写し）から、三角形ごとの位置・UV・スロット・
//! レンダラーを `MeshBakeInput` にする（Unity 版の `BuildMeshBakeInput` と同じ並び）。
//!
//! スロットはメッシュ（レンダラー）の順 × サブメッシュの順の通し番号（`model_triangles` と同じ）。頂点法線は、全部のメッシュが
//! 持っていればそのまま（由来 `authored`）、1 つでも無ければ形から作り直す（折り目 60°、由来 `reconstructed-crease-60`。編集した
//! 法線は再現しない）。接線・頂点カラー・マテリアルの識別は渡さない（接空間法線は UV から接線を作り、ID は頂点カラー・素材の識別を
//! 選べない）。

use pigmentra_core::geometry::MaterialSet;
use pigmentra_core::mesh_maps::{reconstruct_normals, MeshBakeAttributes, MeshBakeInput};

use crate::view3d::model::ViewModel;

/// 法線を形から作り直すときの折り目の角度（Unity 版の取り込みの既定と同じ）。
pub const NORMAL_CREASE_DEGREES: f64 = 60.0;

/// モデルから入力を作る。三角形が無い・位置か UV が有限でない・大きさが 0 なら理由を返す。
pub fn build_input(model: &ViewModel) -> Result<MeshBakeInput, String> {
    let triangles: usize = model.meshes.iter().map(|m| m.triangle_count()).sum();
    let mut corners = Vec::with_capacity(triangles * 9);
    let mut uvs = Vec::with_capacity(triangles * 6);
    let mut slots = Vec::with_capacity(triangles);
    let mut renderers = Vec::with_capacity(triangles);
    let mut authored = Vec::with_capacity(triangles * 9);
    let mut all_authored = true;
    let mut slot = 0i32;
    for (renderer, mesh) in model.meshes.iter().enumerate() {
        if !mesh.is_valid() {
            return Err("メッシュの添字が頂点の数を超えています".into());
        }
        let has_normals = mesh.normals.len() == mesh.positions.len();
        all_authored &= has_normals;
        for sub in &mesh.submeshes {
            for tri in sub.indices.as_chunks::<3>().0 {
                for &i in tri {
                    let p = mesh.positions[i as usize];
                    corners.extend_from_slice(&[p.x, p.y, p.z]);
                    if has_normals {
                        let n = mesh.normals[i as usize];
                        authored.extend_from_slice(&[n.x, n.y, n.z]);
                    }
                    let uv = mesh.uvs.get(i as usize).copied().unwrap_or_default();
                    uvs.extend_from_slice(&[uv.x, uv.y]);
                }
                slots.push(slot);
                renderers.push(renderer as i32);
            }
            slot += 1;
        }
    }
    let (normals, source) = if all_authored && authored.len() == corners.len() {
        (authored, "authored".to_owned())
    } else {
        (
            reconstruct_normals(&corners, NORMAL_CREASE_DEGREES).map_err(|e| e.to_string())?,
            format!("reconstructed-crease-{NORMAL_CREASE_DEGREES}"),
        )
    };
    MeshBakeInput::new(
        corners,
        uvs,
        slots,
        MeshBakeAttributes {
            normals: Some(normals),
            renderers: Some(renderers),
            renderer_names: Some(model.meshes.iter().map(|m| m.name.clone()).collect()),
            uv_channel: 0,
            normal_source: Some(source),
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())
}

/// テクスチャセットのマテリアルの組（サブメッシュが指すマテリアル）を使うスロットの番号（通し番号の昇順・重なり無し。組の
/// マテリアルごとのスロットの和）。
pub fn slots_of_material(model: &ViewModel, material: &MaterialSet) -> Vec<i32> {
    let mut out = Vec::new();
    let mut slot = 0i32;
    for mesh in &model.meshes {
        for sub in &mesh.submeshes {
            if material.contains(sub.material) {
                out.push(slot);
            }
            slot += 1;
        }
    }
    out
}

