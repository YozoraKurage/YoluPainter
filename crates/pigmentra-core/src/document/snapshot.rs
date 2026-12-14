//! 保存用の写し（C# の `PaintDocument.CaptureSnapshot`）。
//!
//! 復旧の書き置きは、描いている最中ではない区切りで文書全体の一貫した写しを**安く**取り、正本への詰め直し（`pigmentra-io` の
//! `NativeDocument::from_core`）と書き込みは別のスレッドで行う。写しは履歴を持たず、画素のタイルは `Arc` を共有する
//! （共有したタイルは、元が次に書くときに元の側が自分のものへ複製する。写しは動かない）。

use super::*;

impl Document {
    /// 履歴を持たない保存用の写しを取る。文書・レイヤー・チャンネルの ID と属性・マスク・選択範囲・残した選択範囲・Normal の設定・手動の ID 色・ベイクの優先・見た目の設定・
    /// `revision` を保ち、タイルは共有する（画素のコピーはしない）。呼んだあとは元を編集してよく、写しは別のスレッドへ
    /// 渡して読める。進行中のストロークがあれば断り、元は何も変えない。
    pub fn capture_snapshot(&self) -> Result<Document, CoreError> {
        self.ensure_no_stroke()?;
        self.snapshot_unchecked()
    }

    /// [`Document::capture_snapshot`] の、進行中のストロークを断らない形（ストロークの最初のダブの前の、画素がまだ変わっていない時だけに使う）。
    pub(crate) fn snapshot_unchecked(&self) -> Result<Document, CoreError> {
        // 項目を全部挙げる（`..` を使わない）: `Document` に項目が増えたら、写すか、写さない理由を書くかをここで決める。
        let Document {
            id,
            width,
            height,
            tile_size,
            layers,
            layer_sets,
            route,
            channels,
            normal_settings,
            selection,
            saved_selections,
            id_colors,
            bake_priority,
            look,
            received_look,
            drawn_look,
            look_serial,
            source_budget,
            stroke_budget,
            undo_budget,
            minimum_undo_steps,
            id_counter,
            revision,
            effects,
            filter_seams,
            // 写さない: batch の最中の印（写しは batch の外）
            batching: _,
            // 写さない: 履歴とその予算の使用量・進行中のストロークの状態・変化の記録（写しは読むだけで、編集も Undo もしない。
            // 変化の記録は元の合成のためのもので、写しの読み手は使わない）
            undo: _,
            redo: _,
            history_bytes: _,
            active: _,
            material: _,
            triangle_fill: _,
            active_target: _,
            next_stroke: _,
            journal: _,
            coalesce: _,
            trim_count: _,
            trimmed_bytes: _,
            saved: _,
        } = self;
        let mut copy = Document::with_tile_size(*width, *height, *tile_size)?;
        copy.id = *id;
        copy.layers = layers.clone();
        copy.layer_sets = layer_sets.clone();
        copy.route = *route;
        copy.channels = channels.clone();
        copy.normal_settings = *normal_settings;
        copy.selection = selection.clone();
        copy.saved_selections = saved_selections.clone();
        copy.id_colors = id_colors.clone();
        copy.bake_priority = bake_priority.clone();
        copy.look = look.clone();
        copy.received_look = received_look.clone();
        copy.drawn_look = drawn_look.clone();
        copy.look_serial = *look_serial;
        copy.source_budget = *source_budget;
        copy.stroke_budget = *stroke_budget;
        copy.undo_budget = *undo_budget;
        copy.minimum_undo_steps = *minimum_undo_steps;
        copy.id_counter = *id_counter;
        copy.revision = *revision;
        copy.filter_seams = *filter_seams;
        // 効果の入力（メッシュマップ・モデル・画像）と予算は写す（写しで合成しても元と同じ値になる）。評価のキャッシュ・元画素の時計・
        // Anchor の署名は写さない（写しは空のキャッシュから評価し直す。持ち込むと別の内容に同じ鍵が付き得る — edit_copy と同じ決まり）
        copy.effects.inputs = effects.inputs.clone();
        copy.effects.inputs_revision = effects.inputs_revision;
        copy.effects.topology_revision = effects.topology_revision;
        copy.effects.working_budget = effects.working_budget;
        copy.effects.cache_budget = effects.cache_budget;
        copy.effects.image_cache_budget = effects.image_cache_budget;
        copy.effects.seam_budget = effects.seam_budget;
        copy.effects.block_pixels = effects.block_pixels;
        Ok(copy)
    }
}

