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

/// 試験用: 読み込みを、放すか取り消されるまで、最初の区切りで止めておく（大きなファイルの読み込みが長いことの代わり。
/// 読み込みの速さに頼らずに、途中で取り消したことを確かめる）。止めるのはパスで指したものだけなので、同じ試験の中の別のファイルや、
/// 並んで走る別の試験の読み込みは止まらない。
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub mod hold {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    static HELD: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

    /// このパスの読み込みを止めておく（放すまで・取り消しが来るまで）。
    #[doc(hidden)]
    pub fn hold(path: &Path) {
        HELD.lock()
            .unwrap()
            .get_or_insert_with(HashSet::new)
            .insert(path.to_path_buf());
    }

    #[doc(hidden)]
    pub fn release(path: &Path) {
        if let Some(held) = HELD.lock().unwrap().as_mut() {
            held.remove(path);
        }
    }

    fn held(path: &Path) -> bool {
        HELD.lock()
            .unwrap()
            .as_ref()
            .is_some_and(|held| held.contains(path))
    }

    /// 読み込みの区切りで呼ぶ。止めてあるパスなら、放される・取り消される（最大 30 秒）まで待つ。
    pub(crate) fn tick(path: &Path, cancel: &AtomicBool) {
        let start = std::time::Instant::now();
        while held(path) && !cancel.load(Ordering::Relaxed) && start.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
