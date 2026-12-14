//! 状態の側から画面へ描き直しを頼む口（egui を知らない）。殻が `egui::Context::request_repaint` を包んで入れ、別のスレッドの仕事は
//! 結果を渡した後に `wake` を呼ぶ。

use std::fmt;
use std::sync::Arc;

/// 描き直しを頼む口。複製は同じ関数を指す。
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Waker {
        Waker(Arc::new(wake))
    }

    /// 描き直しを頼む（包んだ関数を 1 回呼ぶ）。
    pub fn wake(&self) {
        (self.0)();
    }
}

impl fmt::Debug for Waker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Waker")
    }
}

