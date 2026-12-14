//! 名前を付けて文書に残す選択範囲。
//!
//! - 今の選択範囲に名前を付けて残し、あとで今の選択範囲と組み合わせて呼び戻す（置き換え・足す・引く・重なり。呼び戻しは
//!   [`Document::combine_selection`] と同じ 1 回の Undo）。残す・名前を変える・消すも、どれも 1 回の Undo（画素は変えない）。
//! - 文書ごとに最大 [`MAX_SAVED_SELECTIONS`] 個。名前は前後の空白を除いて 1〜[`MAX_SAVED_NAME_CHARS`] 文字、制御文字なし、
//!   文書の中で重ならない（完全に同じ名前だけ。大文字小文字は区別する）。同じ名前で残し直すと、その場所の選択範囲を入れ替える。
//! - 選択範囲は文書と同じ大きさ・タイルの大きさ。キャンバスの大きさを変える操作は、今の選択範囲と同じ道（`resize`）で、残した選択範囲も
//!   新しい大きさへ作り直す（取り消せば元の大きさのものへ戻る。縮小で何も選んでいない所だけが残るものは外し、報告に書く）。
//!   レイヤーの変形（移動・回転）は残した選択範囲を動かさない（残した選択範囲はレイヤーの画素と別のもの）。
//! - 履歴の重さは、入れ替わった選択範囲の大きさ（共有しているものは数えない）。写し（`capture_snapshot`）はそのまま持つ。
//!   画素の予算には数えない（呼び手が全体の予算を決める）。

use crate::Reason;
use std::sync::Arc;

use super::{Command, Document};
use crate::error::CoreError;
use crate::selection::{SelectionCombine, SelectionMask};

/// 1 つの文書に残せる数。
pub const MAX_SAVED_SELECTIONS: usize = 32;
/// 名前の長さの上限（文字数）。
pub const MAX_SAVED_NAME_CHARS: usize = 256;

/// 名前つきの選択範囲 1 つ。
#[derive(Clone, Debug, PartialEq)]
pub struct SavedSelection {
    pub name: String,
    pub mask: SelectionMask,
}

/// 文書が持つ並び（履歴と写しが共有する）。
pub(crate) type SavedList = Arc<Vec<SavedSelection>>;

/// 名前を整える（前後の空白を除く）。空・長すぎる・制御文字つきは断る。
pub fn clean_saved_name(name: &str) -> Result<String, CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::InvalidArgument(Reason::SelectionNameEmpty));
    }
    if name.chars().count() > MAX_SAVED_NAME_CHARS {
        return Err(CoreError::InvalidArgument(Reason::SelectionNameTooLong));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(CoreError::InvalidArgument(
            Reason::SelectionNameHasControlCharacters,
        ));
    }
    Ok(name.to_owned())
}

impl Document {
    /// 名前を付けて残した選択範囲（並びの順）。
    pub fn saved_selections(&self) -> &[SavedSelection] {
        &self.saved_selections
    }

    /// 残した選択範囲が、今の文書の大きさに合うか。
    fn saved_fits(&self, mask: &SelectionMask) -> bool {
        mask.width() == self.width
            && mask.height() == self.height
            && mask.tile_size() == self.tile_size
    }

    /// 並びを入れ替える 1 段（同じ並びなら何もしない）。履歴の重さは、前後で共有していない選択範囲の大きさ。
    fn replace_saved(&mut self, next: Vec<SavedSelection>) -> Result<(), CoreError> {
        if next.len() == self.saved_selections.len()
            && next
                .iter()
                .zip(self.saved_selections.iter())
                .all(|(a, b)| a.name == b.name && a.mask.same_as(&b.mask))
        {
            return Ok(());
        }
        let only_in = |a: &[SavedSelection], b: &[SavedSelection]| -> u64 {
            a.iter()
                .filter(|s| !b.iter().any(|t| t.mask.same_as(&s.mask)))
                .map(|s| s.mask.history_bytes())
                .sum()
        };
        let cost =
            64 + only_in(&next, &self.saved_selections) + only_in(&self.saved_selections, &next);
        let old = self.saved_selections.clone();
        self.execute(
            Command::SavedSelections {
                old,
                new: Arc::new(next),
            },
            cost,
        )
    }

    /// 今の選択範囲に名前を付けて残す（1 回の Undo）。同じ名前があれば、その場所の選択範囲を入れ替える。選択が無い・上限を
    /// 超える（新しい名前のとき）・描いている最中は断る。残した場所（並びの番号）を返す。
    pub fn save_selection(&mut self, name: &str) -> Result<usize, CoreError> {
        self.ensure_no_stroke()?;
        let name = clean_saved_name(name)?;
        let mask = self
            .selection
            .clone()
            .ok_or(CoreError::InvalidArgument(Reason::NoSelection))?;
        let mut next: Vec<SavedSelection> = self.saved_selections.as_ref().clone();
        let at = match next.iter().position(|s| s.name == name) {
            Some(i) => {
                next[i].mask = mask;
                i
            }
            None => {
                if next.len() >= MAX_SAVED_SELECTIONS {
                    return Err(CoreError::InvalidArgument(Reason::TooManySavedSelections));
                }
                next.push(SavedSelection { name, mask });
                next.len() - 1
            }
        };
        self.replace_saved(next)?;
        Ok(at)
    }

    /// 残した選択範囲を消す（1 回の Undo）。
    pub fn delete_saved_selection(&mut self, index: usize) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        let mut next: Vec<SavedSelection> = self.saved_selections.as_ref().clone();
        if index >= next.len() {
            return Err(CoreError::InvalidArgument(Reason::NoSuchSavedSelection));
        }
        next.remove(index);
        self.replace_saved(next)
    }

    /// 残した選択範囲の名前を変える（1 回の Undo）。ほかの選択範囲と同じ名前は断る。今の名前と同じなら何もしない。
    pub fn rename_saved_selection(&mut self, index: usize, name: &str) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        let name = clean_saved_name(name)?;
        let mut next: Vec<SavedSelection> = self.saved_selections.as_ref().clone();
        if index >= next.len() {
            return Err(CoreError::InvalidArgument(Reason::NoSuchSavedSelection));
        }
        if next
            .iter()
            .enumerate()
            .any(|(i, s)| i != index && s.name == name)
        {
            return Err(CoreError::InvalidArgument(Reason::SavedSelectionNameExists));
        }
        next[index].name = name;
        self.replace_saved(next)
    }

    /// 残した選択範囲を今の選択範囲と組み合わせる（置き換え・足す・引く・重なり。1 回の Undo）。文書の大きさと合わないものは断る
    /// （キャンバスの大きさを変える操作は残した選択範囲も作り直すので、合わないのは読み込みの不整合だけ）。
    pub fn recall_saved_selection(
        &mut self,
        index: usize,
        mode: SelectionCombine,
    ) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        let saved = self
            .saved_selections
            .get(index)
            .ok_or(CoreError::InvalidArgument(Reason::NoSuchSavedSelection))?;
        if !self.saved_fits(&saved.mask) {
            return Err(CoreError::InvalidArgument(
                Reason::SelectionSizeDoesNotMatchCanvas,
            ));
        }
        let mask = saved.mask.clone();
        self.combine_selection(&mask, mode)
    }

    /// 文書と一緒に読んだ残した選択範囲を戻す（`selections.json`）: Undo の段も版も増やさない（開いた直後の文書は保存済みのまま）。
    /// 履歴ができた後は断る。数・名前・大きさが決まりに合わなければ、何も戻さずに断る。
    pub fn restore_saved_selections(&mut self, list: Vec<SavedSelection>) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        if !self.undo.is_empty() || !self.redo.is_empty() {
            return Err(CoreError::Unsupported(
                Reason::SavedSelectionsRestoreOnlyAfterLoading,
            ));
        }
        if list.len() > MAX_SAVED_SELECTIONS {
            return Err(CoreError::InvalidArgument(Reason::TooManySavedSelections));
        }
        for (i, s) in list.iter().enumerate() {
            if clean_saved_name(&s.name)? != s.name {
                return Err(CoreError::InvalidArgument(
                    Reason::SelectionNameHasOuterSpaces,
                ));
            }
            if list[..i].iter().any(|t| t.name == s.name) {
                return Err(CoreError::InvalidArgument(Reason::SavedSelectionNameExists));
            }
            if !self.saved_fits(&s.mask) {
                return Err(CoreError::InvalidArgument(
                    Reason::SelectionSizeDoesNotMatchCanvas,
                ));
            }
        }
        self.saved_selections = Arc::new(list);
        Ok(())
    }

    /// 段を当てる・戻す（画素も合成も変えないので、タイルの変化は記録しない）。
    pub(super) fn switch_saved_selections(
        &mut self,
        old: &SavedList,
        new: &SavedList,
        backwards: bool,
    ) {
        self.saved_selections = if backwards { old.clone() } else { new.clone() };
    }
}

