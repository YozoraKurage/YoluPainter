//! 落ちたあとの起動で、復旧の世代が見つかり、開くと落ちる前の絵が戻ること（アプリの状態だけ。画面は描かない）。

use crate::common::drive::Drive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pigmentra_app::engine::{composite_pixel, DVec2};
use pigmentra_app::lang::Lang;
use pigmentra_app::recovery::{DiskSpace, RecoveryAction, RecoverySettings};
use pigmentra_app::state::AppState;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "pigmentra-app-recovery-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn root(&self) -> PathBuf {
        self.0.join("recovery")
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GIB: u64 = 1 << 30;
/// 15 秒ごとに 3 世代を残す。空きがたっぷりあるディスク（置き場の本当の空きに左右されないように）。
fn session(root: &Path) -> AppState {
    let settings = RecoverySettings {
        interval_seconds: 15,
        strokes_between: 0,
        generations_to_keep: 3,
        directory: None,
        ..RecoverySettings::default()
    };
    let mut state = AppState::new_in(64, 64, Lang::Ja);
    state.recovery_mut().set_space_probe(Some(Arc::new(|_| {
        Some(DiskSpace {
            total: 1000 * GIB,
            available: 900 * GIB,
        })
    })));
    state.recovery_enable(root.to_path_buf(), settings).unwrap();
    state
}

/// 1 本のストロークを描いて終える（文書が変わり、保存していない印が付く）。
fn paint(s: &mut AppState, x: f64) {
    let layer = s.selected_layer().unwrap();
    let brush = s.stroke_settings(false);
    let mut stroke = s.doc_mut().begin_stroke(layer, &brush).unwrap();
    stroke
        .add_point(s.doc_mut(), x, 20.0, 1.0, DVec2::ZERO)
        .unwrap();
    s.doc_mut().end_stroke(stroke).unwrap();
    s.set_modified(true);
}

/// 変更のあと、間隔が経つまで進めて、書き込みが終わるまで待つ。
fn write_after(s: &mut AppState, from: Instant) {
    s.recovery_tick_at(from);
    let due = from + Duration::from_secs(s.recovery().settings().interval_seconds as u64 + 1);
    s.recovery_tick_at(due);
    s.recovery_wait();
}

#[test]
fn headless_after_a_crash_the_next_start_offers_the_work_and_opens_it_and_a_clean_close_does_not_ask(
) {
    let dir = TempDir::new("crash");
    let mut s = session(&dir.root());
    paint(&mut s, 10.0);
    write_after(&mut s, Instant::now());
    let painted = composite_pixel(s.doc(), 10, 20);
    assert_ne!(painted, [0, 0, 0, 0]);
    // 落ちた体: `recovery_shutdown` を呼ばずに状態を捨てる（ロックは OS が手放し、印のファイルが残る）。
    assert!(s.recovery().is_idle(), "書き込みが終わってから落とす");
    drop(s);

    // 次の起動: 落ちていたのでウィンドウが開き、世代が 1 つある。
    let mut s2 = session(&dir.root());
    let window = s2
        .ui()
        .recovery_window
        .as_ref()
        .expect("落ちた体の起動でウィンドウが出る");
    assert_eq!(window.rows.len(), 1);
    let row = &window.rows[0];
    assert!(row.crashed && !row.own && row.problem.is_none());
    assert_eq!(window.selected, Some(0), "新しい読める世代を選んでおく");
    // 開くと落ちる前の絵が戻り、保存していない扱いになる。
    s2.recovery_apply(RecoveryAction::Open);
    assert_eq!(
        composite_pixel(s2.doc(), 10, 20),
        painted,
        "{}",
        s2.message()
    );
    assert!(s2.modified(), "開いた世代はまだ保存していない");
    s2.recovery_shutdown();

    // 正しく閉じた次の起動では出ない（落ちたときの世代は、捨てるまで残る）。
    let mut s3 = session(&dir.root());
    assert!(s3.ui().recovery_window.is_none(), "前の実行は落ちていない");
    s3.recovery_apply(RecoveryAction::OpenWindow);
    let rows = &s3.ui().recovery_window.as_ref().unwrap().rows;
    let crashed: Vec<bool> = rows.iter().map(|r| r.crashed).collect();
    assert!(crashed.contains(&true), "{crashed:?}");
    s3.recovery_shutdown();
}
