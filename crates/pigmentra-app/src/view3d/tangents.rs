//! 接線（法線マップの向き）: Unity の `Mesh.RecalculateTangents` と同じ MikkTSpace（`bevy_mikktspace`。参照実装とバイトまで同じ出力）で、
//! 三角形の角ごとに作る。法線マップは Pigmentra の Normal の出力（OpenGL の Y+、緑 = +V）で、シェーダーは
//! `normalize(T × x + B × y + N × z)`、`B = cross(N, T) × w`（Unity の頂点シェーダーと同じ）で読む。
//!
//! - 角ごと（`ensure_mesh` が上げる頂点の並びと同じ: メッシュ → サブメッシュ → 三角形 → 3 つの角）。Unity は頂点ごとに 1 つへまとめるが、
//!   ここは MikkTSpace が角ごとに出す値をそのまま使う（UV の継ぎ目・ミラーの境で頂点を共有していても接線が混ざらない。ベイクと
//!   同じ接空間になる）。
//! - `w` は従接線の向きの符号。MikkTSpace が返す従接線（V が増える向き）と `cross(N, T)` の向きの一致で決める（座標系が左手でも右手でも
//!   同じ式。Unity の組み込みのメッシュの `w = −1` と同じ意味になる）。
//! - UV が無いメッシュ・縮退した三角形は、法線に直交する適当な接線（w = 1）。UV が無ければ描けず、法線マップも読まない。

use bevy_mikktspace::{generate_tangents, Geometry, TangentSpace};
use pigmentra_core::geometry::ModelMesh;
use pigmentra_core::glam::Vec3;

/// 角 1 つの接線（xyz = 接線、w = 従接線の向きの符号）。
pub type Tangent = [f32; 4];

struct Corners<'a> {
    mesh: &'a ModelMesh,
    normals: Vec<Vec3>,
    /// 三角形ごとの 3 つの頂点の添字（サブメッシュを順に並べたもの）。
    triangles: Vec<[u32; 3]>,
    out: Vec<Tangent>,
}

impl Geometry for Corners<'_> {
    fn num_faces(&self) -> usize {
        self.triangles.len()
    }
    fn num_vertices_of_face(&self, _face: usize) -> usize {
        3
    }
    fn position(&self, face: usize, vert: usize) -> [f32; 3] {
        self.mesh.positions[self.triangles[face][vert] as usize].to_array()
    }
    fn normal(&self, face: usize, vert: usize) -> [f32; 3] {
        self.normals[self.triangles[face][vert] as usize].to_array()
    }
    fn tex_coord(&self, face: usize, vert: usize) -> [f32; 2] {
        self.mesh
            .uvs
            .get(self.triangles[face][vert] as usize)
            .copied()
            .unwrap_or_default()
            .to_array()
    }
    fn set_tangent(&mut self, space: Option<TangentSpace>, face: usize, vert: usize) {
        let corner = face * 3 + vert;
        let normal = self.normals[self.triangles[face][vert] as usize];
        self.out[corner] = match space {
            Some(s) => encode(normal, s),
            None => fallback(normal),
        };
    }
}

/// 法線に直交する適当な接線（w = 1）。
fn fallback(normal: Vec3) -> Tangent {
    let helper = if normal.x.abs() < 0.9 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let t = (helper - normal * normal.dot(helper)).normalize_or_zero();
    let t = if t == Vec3::ZERO { Vec3::X } else { t };
    [t.x, t.y, t.z, 1.0]
}

fn encode(normal: Vec3, space: TangentSpace) -> Tangent {
    let t = Vec3::from_array(space.tangent());
    let b = Vec3::from_array(space.bi_tangent());
    if !t.is_finite() || !b.is_finite() || t.length_squared() < 1e-12 {
        return fallback(normal);
    }
    // 従接線の向き（V が増える向き）に合う側の符号
    let w = if normal.cross(t).dot(b) < 0.0 {
        -1.0
    } else {
        1.0
    };
    [t.x, t.y, t.z, w]
}

/// メッシュ 1 つの角ごとの接線（サブメッシュ → 三角形 → 角の順。`positions` と `uvs` が合わなければ全部 `fallback`）。
pub fn mesh_tangents(mesh: &ModelMesh) -> Vec<Tangent> {
    let normals = mesh.vertex_normals();
    let triangles: Vec<[u32; 3]> = mesh
        .submeshes
        .iter()
        .flat_map(|s| s.indices.as_chunks::<3>().0.iter().copied())
        .collect();
    let n = triangles.len() * 3;
    let usable = mesh.uvs.len() == mesh.positions.len() && normals.len() == mesh.positions.len();
    let mut corners = Corners {
        mesh,
        normals,
        triangles,
        out: vec![[1.0, 0.0, 0.0, 1.0]; n],
    };
    if usable && n > 0 {
        // 失敗の型は空（将来の予約）。出力は埋めてあるので、起きても法線マップの向きが乱れるだけ
        let _ = generate_tangents(&mut corners);
    } else {
        for t in 0..corners.triangles.len() {
            for v in 0..3 {
                let normal = corners.normals[corners.triangles[t][v] as usize];
                corners.out[t * 3 + v] = fallback(normal);
            }
        }
    }
    corners.out
}

/// モデルの全メッシュの角ごとの接線（メッシュの並び）。
pub fn model_tangents(meshes: &[ModelMesh]) -> Vec<Tangent> {
    meshes.iter().flat_map(mesh_tangents).collect()
}

