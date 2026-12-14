//! 試験用の小さな ASCII の FBX（四角い板をメッシュごとに並べ、板ごとにマテリアルを当てる）。ufbx が読める最小の形で、
//! 材料の無い板はマテリアルを持たない（読み込みが「マテリアルなし」にする）。

/// メッシュ 1 つ: 名前と、板ごとのマテリアルの番号（`None` はマテリアルなし）。
pub struct MeshSpec<'a> {
    pub name: &'a str,
    pub quads: Vec<Option<usize>>,
}
