//! 見た目の設定（[`crate::look::MaterialLook`]）の読み書きと Undo。画素も合成も変えないので、変化の記録（タイル）は付けない。

use crate::Reason;
use std::sync::Arc;

use super::{CoalesceKey, Command, Document};
use crate::look::{MaterialLook, ReceivedLook};
use crate::CoreError;

impl Document {
    /// 見た目の設定（利用者の設定。3D ビューの描き方と lilToon の値）。描くときは [`Document::drawn_look`]。
    pub fn look(&self) -> &MaterialLook {
        &self.look
    }

    /// 描く見た目: 受けた見た目（[`Document::received_look`]）があればその値の上に利用者の設定を重ねたもの、無ければ利用者の設定。
    pub fn drawn_look(&self) -> &MaterialLook {
        self.drawn_look.as_deref().unwrap_or(&self.look)
    }

    /// 外から受けた見た目（Live Link。無ければ None）。
    pub fn received_look(&self) -> Option<&ReceivedLook> {
        self.received_look.as_deref()
    }

    /// 描く見た目が変わるたびに増える番号（利用者の設定・受けた見た目・Undo・Redo のどれでも。描き直しの鍵）。
    pub fn look_serial(&self) -> u64 {
        self.look_serial
    }

    /// 外から受けた見た目を置き換える（None は外す）。Undo の段も版も増やさない（受け取りは利用者の操作ではなく、Undo で戻すと
    /// 外の本物と食い違う。保存するかは呼び手が決める）。描いている間も置き換えられる（画素には触らない）。同じものなら何もしない。
    /// 形の検査に通らないものは断り、何も変えない。変えたら true。
    pub fn set_received_look(&mut self, received: Option<ReceivedLook>) -> Result<bool, CoreError> {
        if let Some(r) = &received {
            r.validate()?;
        }
        if self.received_look.as_deref() == received.as_ref() {
            return Ok(false);
        }
        self.received_look = received.map(Arc::new);
        self.refresh_drawn_look();
        Ok(true)
    }

    /// 描く見た目を作り直す（利用者の設定か受けた見た目が変わったら）。
    pub(super) fn refresh_drawn_look(&mut self) {
        self.drawn_look = self
            .received_look
            .as_ref()
            .map(|r| Arc::new(self.look.over(&r.look)));
        self.look_serial = self.look_serial.wrapping_add(1);
    }

    /// 見た目の設定を変える。1 回の Undo（`coalesce` ならスライダーのドラッグを 1 段にまとめる。まとめは `end_coalescing` まで）。
    /// 同じ設定なら何もしない。形の検査（[`MaterialLook::validate`]）に通らない設定は断り、何も変えない。
    pub fn set_look(&mut self, look: MaterialLook, coalesce: bool) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        look.validate()?;
        if *self.look == look {
            return Ok(());
        }
        let cost = self.look.history_cost() + look.history_cost();
        let old = self.look.clone();
        self.record(
            Command::Look {
                old,
                new: Arc::new(look),
            },
            cost,
            coalesce.then_some(CoalesceKey::Look),
        )
    }

    /// 読み込み直後に見た目の設定を戻す。履歴・版を増やさない（読み込み直後だけ。履歴があれば断る）。
    pub fn restore_look(&mut self, look: MaterialLook) -> Result<(), CoreError> {
        self.ensure_no_stroke()?;
        if !self.undo.is_empty() || !self.redo.is_empty() {
            return Err(CoreError::Unsupported(Reason::LookRestoreOnlyAfterLoading));
        }
        look.validate()?;
        self.look = Arc::new(look);
        self.refresh_drawn_look();
        Ok(())
    }
}

