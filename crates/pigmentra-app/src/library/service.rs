//! サムネイルと項目の情報を別のスレッドで作る仕事場。描いている間も画面のスレッドを止めない。
//!
//! 画面は毎フレーム `begin_frame` のあと、いま見えている項目だけを `request` する（札は呼び出し側が決める。同じ札の仕事は 1 つだけ受ける）。
//! 仕事は受けた順に少数のスレッドが 1 つずつ走らせ、できた結果は `poll` で画面のスレッドが受け取る（1 回に受け取る数を絞れる）。
//! スクロールで見えなくなった項目の仕事は、始める前に捨てる（`STALE_FRAMES` フレーム見に来なければ）ので、速く動かしても見えている所が
//! 後回しにならない。捨てた札は、また見えれば、もう一度頼める。仕事の途中は止められないが、`Cancel` を見て切り上げられ、
//! 仕事場を落とす（プロジェクトを替える・パネルを閉じる）と、残りの仕事は始めず、走っている仕事の結果は捨てる。
//! 仕事がパニックしても、スレッドは続き、結果は `None` で返す（札が残り続けて頼み直し続けることはない）。
use std::collections::{HashMap, VecDeque};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use crate::state::Waker;

/// この数のフレームのあいだ見に来なかった項目の仕事は、始める前に捨てる。
pub const STALE_FRAMES: u64 = 3;

/// 仕事への取り消しの旗（仕事場を落としたときに立つ）。
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn set(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// 旗そのもの（ファイルを読み書きする関数へ渡す）。
    pub fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

pub type Work<R> = Box<dyn FnOnce(&Cancel) -> R + Send>;

struct Job<R> {
    key: String,
    work: Work<R>,
}

#[doc(hidden)]
pub struct Queue<R> {
    jobs: VecDeque<Job<R>>,
    /// 頼んであって、結果をまだ画面が受け取っていない札（走る前・走っている間・結果の受け取り待ち）と、最後に見に来たフレーム。
    wanted: HashMap<String, u64>,
    frame: u64,
    running: usize,
    held: bool,
    pub spawned: bool,
}

#[doc(hidden)]
pub struct Shared<R> {
    pub queue: Mutex<Queue<R>>,
    wake: Condvar,
    idle: Condvar,
    cancel: Cancel,
    repaint: Mutex<Option<Waker>>,
}

/// 結果 `R` を別のスレッドで作る仕事場。
pub struct Service<R: Send + 'static> {
    pub shared: Arc<Shared<R>>,
    tx: Sender<(String, Option<R>)>,
    rx: Receiver<(String, Option<R>)>,
    workers: usize,
}

impl<R: Send + 'static> Service<R> {
    /// スレッドは最初の仕事を頼むまで起こさない。
    pub fn new(workers: usize) -> Service<R> {
        let (tx, rx) = channel();
        Service {
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue {
                    jobs: VecDeque::new(),
                    wanted: HashMap::new(),
                    frame: 0,
                    running: 0,
                    held: false,
                    spawned: false,
                }),
                wake: Condvar::new(),
                idle: Condvar::new(),
                cancel: Cancel::default(),
                repaint: Mutex::new(None),
            }),
            tx,
            rx,
            workers: workers.max(1),
        }
    }

    /// できたときに画面を描き直させる口。
    pub fn set_waker(&self, waker: Waker) {
        *self.shared.repaint.lock().unwrap() = Some(waker);
    }

    /// 新しいフレームの始まり（見に来た印の時計を進める）。
    pub fn begin_frame(&self) {
        self.shared.queue.lock().unwrap().frame += 1;
    }

    /// 札 `key` の仕事を頼む（すでに頼んであれば、見に来たことだけを覚える。仕事を作る `make` は、新しく頼むときだけ呼ぶ）。
    /// 新しく頼んだら true。
    pub fn request(&self, key: &str, make: impl FnOnce() -> Work<R>) -> bool {
        let mut q = self.shared.queue.lock().unwrap();
        let frame = q.frame;
        if let Some(seen) = q.wanted.get_mut(key) {
            *seen = frame;
            return false;
        }
        q.wanted.insert(key.to_owned(), frame);
        q.jobs.push_back(Job {
            key: key.to_owned(),
            work: make(),
        });
        let first = !q.spawned;
        q.spawned = true;
        drop(q);
        if first {
            self.spawn();
        }
        self.shared.wake.notify_one();
        true
    }

    fn spawn(&self) {
        for n in 0..self.workers {
            let shared = self.shared.clone();
            let tx = self.tx.clone();
            // スレッドを立てられなくても、画面は動き続ける（札は頼みっぱなしで、結果が来ないだけ）
            let _ = std::thread::Builder::new()
                .name(format!("pigmentra-thumbnails-{n}"))
                .spawn(move || worker(shared, tx));
        }
    }

    /// できた結果を `max` 個まで受け取る（無ければ空）。仕事がパニックしたものは `None`。
    pub fn poll(&self, max: usize) -> Vec<(String, Option<R>)> {
        let mut out = Vec::new();
        while out.len() < max {
            let Ok(done) = self.rx.try_recv() else { break };
            out.push(done);
        }
        if !out.is_empty() {
            let mut q = self.shared.queue.lock().unwrap();
            for (key, _) in &out {
                q.wanted.remove(key);
            }
        }
        out
    }

    /// 頼んであって、結果をまだ受け取っていない数。
    pub fn pending(&self) -> usize {
        self.shared.queue.lock().unwrap().wanted.len()
    }

    /// 札がまだ頼んであって、結果を受け取っていないか。
    pub fn is_pending(&self, key: &str) -> bool {
        self.shared.queue.lock().unwrap().wanted.contains_key(key)
    }

    /// 試験用: true の間、新しい仕事を始めない（走っている仕事は続く）。
    pub fn hold(&self, hold: bool) {
        self.shared.queue.lock().unwrap().held = hold;
        self.shared.wake.notify_all();
    }

    /// 試験用: 走る前の仕事と走っている仕事がなくなるまで待つ（結果は `poll` で受け取る）。
    pub fn wait_done(&self) {
        let mut q = self.shared.queue.lock().unwrap();
        while !q.jobs.is_empty() || q.running > 0 {
            q = self.shared.idle.wait(q).unwrap();
        }
    }
}

impl<R: Send + 'static> Drop for Service<R> {
    fn drop(&mut self) {
        self.shared.cancel.set();
        let mut q = self.shared.queue.lock().unwrap();
        q.jobs.clear();
        drop(q);
        self.shared.wake.notify_all();
    }
}

fn worker<R: Send + 'static>(shared: Arc<Shared<R>>, tx: Sender<(String, Option<R>)>) {
    loop {
        let job = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if shared.cancel.is_set() {
                    return;
                }
                if !q.held {
                    if let Some(job) = q.jobs.pop_front() {
                        let fresh = q
                            .wanted
                            .get(&job.key)
                            .is_some_and(|seen| seen + STALE_FRAMES >= q.frame);
                        if fresh {
                            q.running += 1;
                            break job;
                        }
                        // 見に来なくなった項目の仕事は捨てる（また見えれば頼み直せる）
                        q.wanted.remove(&job.key);
                        if q.jobs.is_empty() && q.running == 0 {
                            shared.idle.notify_all();
                        }
                        continue;
                    }
                }
                q = shared.wake.wait(q).unwrap();
            }
        };
        let Job { key, work } = job;
        // 受け止めて続ける panic は、落ちた記録にしない（次の起動に「落ちました」と出さず、普段のログに 1 行だけ書く）
        let result = crate::crash::handled(AssertUnwindSafe(|| work(&shared.cancel))).ok();
        let cancelled = shared.cancel.is_set();
        // 結果を渡してから「走っていない」ことにする（`wait_done` が返ったときには、結果は受け口に入っている）
        if !cancelled {
            let _ = tx.send((key, result));
            if let Some(waker) = shared.repaint.lock().unwrap().as_ref() {
                waker.wake();
            }
        }
        {
            let mut q = shared.queue.lock().unwrap();
            q.running -= 1;
            if q.jobs.is_empty() && q.running == 0 {
                shared.idle.notify_all();
            }
        }
        if cancelled {
            return;
        }
    }
}
