//! 別のスレッドの仕事の共通の部品（結果の受け口と取り消しの旗 `Worker`）と、仕事の表 `JOBS`（動いている間の描き直し・進み具合の札・
//! 閉じる前の確かめ・終わる前に止める・確認のウィンドウ）。仕事を 1 つ足すときは、機能のモジュールに `JobSpec` を置き、`JOBS` に並べる。
//! 毎フレームの結果の受け取り（`poll_*`）は表に入れない（`app.rs` の並びの間に予算の同期などが挟まり、順に意味があるため）。
//!
//! `Worker` にしない仕事:
//! - `update/mod.rs` の `Job`: 取り消しの旗は通信の口（`update::http::Link`）が持ち、差し替えられる通信のレイヤーと共有する。
//! - `project/save.rs` の `Job`: 保存は途中で止めない（取り消しの旗が無い）。進み具合を画面と共有の `Shared` で持つ。
//! - `library/service.rs` の `Job<R>`: 待ち行列の 1 つの要素（スレッドを仕事ごとに作らず、取り消しの旗も列で 1 つ）。

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::lang::Lang;
use crate::state::{Action, AppState};

/// 仕事の中から見る取り消しの旗。
#[derive(Clone, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// 取り消しを頼まれたか。
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// 旗そのもの（取り消しを見る core・io の関数へ渡す）。
    pub fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

/// 受け口を 1 回見た結果。
#[derive(Debug)]
pub enum Polled<M> {
    /// まだ何も届いていない。
    Empty,
    Message(M),
    /// 仕事が知らせずに止まった（送り口が捨てられた。スレッドの異常など）。
    Lost,
}

/// 別のスレッドで走る仕事の、画面の側の口（結果の受け口と取り消しの旗）。
pub struct Worker<M> {
    rx: Receiver<M>,
    cancel: Arc<AtomicBool>,
    cancel_on_drop: bool,
}

impl<M: Send + 'static> Worker<M> {
    /// 名前を付けたスレッドで `work` を始める。スレッドを作れなければ誤りを返す（仕事は始まらない）。
    pub fn spawn(
        name: &str,
        work: impl FnOnce(Sender<M>, Cancel) + Send + 'static,
    ) -> io::Result<Worker<M>> {
        Self::spawn_on(
            std::thread::Builder::new().name(name.into()),
            Arc::default(),
            work,
        )
    }

    /// スレッドの作り方（名前・スタックの大きさ）と、取り消しの旗を渡して始める（旗をほかの所にも登録しておく仕事のため）。
    pub fn spawn_on(
        builder: std::thread::Builder,
        cancel: Arc<AtomicBool>,
        work: impl FnOnce(Sender<M>, Cancel) + Send + 'static,
    ) -> io::Result<Worker<M>> {
        let (tx, rx) = channel();
        let flag = Cancel(cancel.clone());
        builder.spawn(move || work(tx, flag))?;
        Ok(Worker {
            rx,
            cancel,
            cancel_on_drop: false,
        })
    }

    /// スレッドの無い受け口と、その送り口（試験用: 終わらない仕事を置く。送り口を持っているあいだは走っているまま）。
    #[doc(hidden)]
    pub fn parked() -> (Worker<M>, Sender<M>) {
        let (tx, rx) = channel();
        (
            Worker {
                rx,
                cancel: Arc::default(),
                cancel_on_drop: false,
            },
            tx,
        )
    }
}

impl<M> Worker<M> {
    /// 受け口を捨てたら、取り消しの旗も立てる（結果の行き先が無くなる仕事。走り続けても受ける者がいない）。
    pub fn cancel_on_drop(mut self) -> Self {
        self.cancel_on_drop = true;
        self
    }

    /// 取り消しを頼む（止まるのは仕事が次に旗を見たとき）。
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_canceled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// 届いた物を 1 つ受ける（待たない）。
    pub fn poll(&self) -> Polled<M> {
        match self.rx.try_recv() {
            Ok(m) => Polled::Message(m),
            Err(TryRecvError::Empty) => Polled::Empty,
            Err(TryRecvError::Disconnected) => Polled::Lost,
        }
    }

    /// 届くまで、`timeout` まで待つ（試験の待ち）。待ちきれなければ `Empty`。
    #[doc(hidden)]
    pub fn wait(&self, timeout: std::time::Duration) -> Polled<M> {
        match self.rx.recv_timeout(timeout) {
            Ok(m) => Polled::Message(m),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Polled::Empty,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Polled::Lost,
        }
    }
}

impl<M> Drop for Worker<M> {
    fn drop(&mut self) {
        if self.cancel_on_drop {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }
}

// ───────── 仕事の表 ─────────

/// 進み具合の札の 1 行（右下に出す。文と進み具合と取消）。
pub struct JobCard {
    pub text: String,
    /// 割合（分からない仕事は None。往復する帯）。
    pub fraction: Option<f32>,
    /// 取り消す操作（保存は取り消せない）。
    pub cancel: Option<Action>,
    pub canceling: bool,
}

/// 仕事の表の 1 行。欄が None の物は、その並びに入らない。
pub struct JobSpec {
    /// 札の id（取消のボタンの id にも使う）。重ならない。
    pub id: &'static str,
    /// 動いている（`repaint` なら描き直し続ける。`cancel` があれば、終わる前に止まるまで待つ）。
    pub busy: fn(&AppState) -> bool,
    /// 動いている間は描き直し続ける（進み具合・終わりを受ける）。
    pub repaint: bool,
    /// 進み具合の札。
    pub card: Option<fn(&AppState, Lang) -> Option<JobCard>>,
    /// 閉じる前の確かめに挙げる（閉じると取り消される、利用者が結果を待っている仕事）。
    pub close: Option<fn(&AppState) -> Option<CloseJob>>,
    /// 終わる前に止める。
    pub cancel: Option<fn(&mut AppState)>,
    /// 止めて待つ間に結果を受ける。
    pub poll_while_stopping: Option<fn(&mut AppState)>,
    /// 確かめ・結果のウィンドウが開いている（キーの割り当てを止める）。
    pub modal: Option<fn(&AppState) -> bool>,
}

impl JobSpec {
    /// 欄を持たない行（`busy` だけ）。
    pub const fn new(id: &'static str, busy: fn(&AppState) -> bool) -> JobSpec {
        JobSpec {
            id,
            busy,
            repaint: false,
            card: None,
            close: None,
            cancel: None,
            poll_while_stopping: None,
            modal: None,
        }
    }
}

/// 動いていることの無い行（確認のウィンドウだけの行）の `busy`。
pub fn never(_: &AppState) -> bool {
    false
}

/// 仕事の表（札・閉じる前の確かめ・止める順はこの順）。
pub const JOBS: &[JobSpec] = &[
    crate::bake::JOB,
    crate::bake::CHECK_JOB,
    crate::export::JOB,
    crate::psd::JOB,
    crate::distribute::JOB,
    crate::brushes::import::JOB,
    crate::project::save::JOB,
    crate::newproject::JOB,
    crate::update::JOB,
    crate::brushes::clipstudio::JOB,
    crate::recovery::JOB,
    crate::layerops::JOB,
    crate::library::JOB,
    crate::shelf::JOB,
    crate::view3d::pose::JOB,
    crate::uv_wireframe::overlap::JOB,
    crate::textlayer::JOB,
    crate::dropin::JOB,
    crate::windows::ABOUT_JOB,
];

/// 動いている間は描き直し続ける仕事が動いている。
pub fn repaint_needed(app: &AppState) -> bool {
    JOBS.iter().any(|j| j.repaint && (j.busy)(app))
}

/// 確認のウィンドウや結果のウィンドウが開いている。
pub fn modal_open(app: &AppState) -> bool {
    JOBS.iter().any(|j| j.modal.is_some_and(|m| m(app)))
}

/// 進み具合の札（表の順）と、その id。
pub fn cards(app: &AppState, lang: Lang) -> Vec<(&'static str, JobCard)> {
    JOBS.iter()
        .filter_map(|j| Some((j.id, j.card?(app, lang)?)))
        .collect()
}

/// 閉じる前に知らせる仕事（走っていて、利用者が結果を待っている物）。閉じると取り消される。
/// 保存は含まない（保存は閉じる流れが終わるまで待つ。`PigmentraApp::close_flow`）。画面に出ない裏の仕事（サムネイル・一覧の読み込み・
/// 更新の確かめ）は、結果を待っていないので含まない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseJob {
    Bake,
    Export,
    PsdImport,
    PsdExport,
    Distribute,
    UpdateDownload,
    BrushImport,
    /// ライブラリのフォルダへの書き込み（ライブラリへ入れる・ファイルを足す）。
    LibraryWrite,
    /// レイヤーの素材（スマートマテリアル・マスク）の保存。
    ShelfSave,
    /// 個人のライブラリのファイルのプロジェクトへの取り込み。
    ShelfImport,
}

impl CloseJob {
    /// 確かめの文に出す名前（仕事の札・メニューの名前と同じ言い方）。
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            CloseJob::Bake => lang.t("jobs-bake"),
            CloseJob::Export => lang.t("jobs-export"),
            CloseJob::PsdImport => lang.t("jobs-psd-import"),
            CloseJob::PsdExport => lang.t("jobs-psd-export"),
            CloseJob::Distribute => lang.t("jobs-save-for-distribution"),
            CloseJob::UpdateDownload => lang.t("jobs-update-download"),
            CloseJob::BrushImport => lang.t("jobs-brush-import"),
            CloseJob::LibraryWrite => lang.t("jobs-writing-to-the-library"),
            CloseJob::ShelfSave => lang.t("jobs-saving-a-material"),
            CloseJob::ShelfImport => lang.t("jobs-importing-a-material"),
        }
    }
}

/// 閉じると取り消される、走っている仕事（仕事の表 `JOBS` の順）。保存は含まない。更新のために終わるとき（更新のダウンロードは
/// 済んでいる）も、走っている物は挙げる（呼び手が、更新の流れでは聞かない）。
pub fn close_jobs(app: &AppState) -> Vec<CloseJob> {
    JOBS.iter().filter_map(|j| j.close?(app)).collect()
}

/// 止める仕事を取り消し（表の順）、止まるのを `wait` まで待つ（待つ間も結果を受ける）。
pub fn stop(app: &mut AppState, wait: Duration) {
    request_stop(app);
    wait_stopped(app, wait);
}

/// 止める仕事の取り消しを頼むだけ（待たない）。先に頼んでおけば、利用者の答えを待つウィンドウを出している間も仕事が止まっていく。
/// 止まるのを待つのは [`wait_stopped`]。
pub fn request_stop(app: &mut AppState) {
    for job in JOBS {
        if let Some(cancel) = job.cancel {
            cancel(app);
        }
    }
}

/// 止める仕事が止まるのを `wait` まで待つ（待つ間も結果を受ける）。取り消しは [`request_stop`] が頼む。
pub fn wait_stopped(app: &mut AppState, wait: Duration) {
    let start = Instant::now();
    while JOBS.iter().any(|j| j.cancel.is_some() && (j.busy)(app)) && start.elapsed() < wait {
        for job in JOBS {
            if let Some(poll) = job.poll_while_stopping {
                poll(app);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 試験の待ち: `busy` が下りるまで `poll` で受け続ける（上限は 120 秒。越えたら `what` を添えて panic）。
#[doc(hidden)]
pub fn wait_until_idle(
    app: &mut AppState,
    what: &str,
    busy: impl Fn(&AppState) -> bool,
    mut poll: impl FnMut(&mut AppState),
) {
    let start = Instant::now();
    while busy(app) {
        poll(app);
        if !busy(app) {
            break;
        }
        assert!(start.elapsed().as_secs() < 120, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
