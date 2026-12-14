//! FBX を読むスレッドの控えと進み具合。読み込みは別のスレッドで走り、画面のスレッドは結果の受け口（`Loading`・`PrepareJob`）しか持たない。
//! 受け口が捨てられても（ウィンドウを閉じた・別のモデルを読み始めた）、スレッドは取消の旗を見て止まる。終わるときは、走っているスレッドが
//! 止まるのを待てるように、読み込みを始めるたびにここへ旗を登録する（結果の受け口とは別に持つ: 受け口を捨てたあとのスレッドも数える）。

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// 読み込みの進み具合（0〜1。読み込みのスレッドが書き、画面のスレッドが読む）。
#[derive(Debug, Default)]
pub struct LoadProgress(AtomicU32);

impl LoadProgress {
    /// 進み具合を書く（戻さない）。
    pub(super) fn set(&self, fraction: f32) {
        // 0 は「まだ知らせていない」。知らせた値は 1 を足して持つ
        let stored = 1 + (fraction.clamp(0.0, 1.0) * 1000.0) as u32;
        self.0.fetch_max(stored, Ordering::Relaxed);
    }

    /// 進み具合（まだ知らせが来ていなければ None）。
    pub fn fraction(&self) -> Option<f32> {
        match self.0.load(Ordering::Relaxed) {
            0 => None,
            stored => Some((stored - 1) as f32 / 1000.0),
        }
    }
}

/// 走っている読み込みのスレッド 1 つ。
struct Thread {
    cancel: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

/// このビューが始めた読み込みのスレッド（終わったものは次の登録のときに外す）。
#[derive(Default)]
pub struct Loads(Vec<Thread>);

impl Loads {
    /// スレッドの旗を登録して、終わったときに立てる札（スレッドが持つ）を返す。
    pub(super) fn register(&mut self, cancel: &Arc<AtomicBool>) -> Finished {
        self.0.retain(|t| !t.finished.load(Ordering::Acquire));
        let finished = Arc::new(AtomicBool::new(false));
        self.0.push(Thread {
            cancel: cancel.clone(),
            finished: finished.clone(),
        });
        Finished(finished)
    }

    /// 走っている読み込みを全部取り消す（止まるのは次の区切り）。
    pub fn cancel_all(&self) {
        for t in &self.0 {
            t.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// まだ終わっていないスレッドの数。
    pub fn running(&self) -> usize {
        self.0
            .iter()
            .filter(|t| !t.finished.load(Ordering::Acquire))
            .count()
    }
}

/// スレッドの終わりに立つ札（panic で抜けても立つ）。
pub(super) struct Finished(Arc<AtomicBool>);

impl Drop for Finished {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}


