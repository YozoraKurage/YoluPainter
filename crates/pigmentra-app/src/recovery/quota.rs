//! 復旧が使うディスクの量の数え方と、上限を超えたときの消し方。
//!
//! **数え方**: 置き場の根の下の、プールの名前のフォルダ（`pool::pools`）ごとに、ファイルの長さの合計（共有の中身 `contents/` も、
//! 作りかけも、印のファイルも含む。シンボリックリンクは辿らない）。根の下のほかのもの（Unity 版の `recovery-<guid>` を含む）は
//! 数えず、消しもしない。別のウィンドウが動かしているプールは数えるが、消さない。
//!
//! **消し方**（`enforce`）: 合計が上限（`Limits::cap`）を超えているときだけ、古い世代から（世代の名前の順 = 時刻の順。プールをまたぐ）
//! 消す。消すのは「消すと空く量」が 0 でない世代で、世代が使う共有の中身は、残る世代のどれも使わなくなったものだけが空く
//! （実際の削除は `GenerationStore::remove_generation`。使われなくなった中身をそこで消す）。守る世代:
//! - この実行のプールの、いちばん新しい読める世代
//! - 落ちた実行のプールごとの、いちばん新しい読める世代（その世代が 30 日より古くなるまで。それ以降はほかの世代と同じ扱いで、
//!   上限を超えているときだけ古いほうから消える）
//!
//! 世代を消す前に、動いていないプール（`.save.lock` が取れるもの）の、落ちた書き込みの残り（`.staging-*`・どの世代も使わない
//! 共有の中身。`GenerationStore::reclaim_abandoned`）を片付ける。世代を消しても減らず、情報も失わないので、先にこれで収まるなら
//! 世代は 1 つも消さない。読めない（壊れた）世代は、残ると共有の中身が消せなくなるので、読める世代より先に消す。
//!
//! 守る世代だけで上限を超えているときは、それ以上消さず、超えたままにする（`Trimmed::over`）。消した回のあとに実際の量が見積もりより
//! 減っていなければ（見積もりが外れている）、それ以上は世代を消さない。
//! 残す数（`generations_to_keep`）による整理は別で、この上限は、数の整理を通ったあとに足す 2 つ目の歯止め。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pigmentra_io::{Footprint, GenerationFootprint, GenerationStore};

use super::pool::{self, Kind};
use super::settings::DiskBudget;
use super::space::{DiskSpace, SpaceProbe};

/// 落ちた実行の最新の世代を、利用者が捨てなくても守る日数（設定にしない定数）。
pub const CRASHED_KEEP_DAYS: u64 = 30;
const DAY_MS: u64 = 86_400_000;

/// 上限を決めるもの（利用者の選び・空きの確かめ）。
#[derive(Clone)]
pub struct Limits {
    pub budget: DiskBudget,
    pub probe: SpaceProbe,
    /// 試験用: 上限のバイト数を直に指定する（選びと空きを見ない）。
    pub cap_override: Option<u64>,
}

impl Limits {
    /// 置き場のあるボリュームの空き。
    pub fn space(&self, root: &Path) -> Option<DiskSpace> {
        (self.probe)(root)
    }

    /// 上限（バイト）。`used` は復旧が今使っている量（自動は、空き + 使っている量の 10% を見る）。
    pub fn cap(&self, root: &Path, used: u64) -> u64 {
        self.cap_override
            .unwrap_or_else(|| self.budget.cap(self.space(root).map(|d| d.available), used))
    }
}

/// 復旧が使っている量（バイト）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// この実行のプール。
    pub own: u64,
    /// 落ちた実行のプール。
    pub crashed: u64,
    /// 正しく閉じた実行のプール。
    pub closed: u64,
    /// 別のウィンドウが動かしているプール（数えるだけで消さない）。
    pub others: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.own + self.crashed + self.closed + self.others
    }
}

/// 根の下のプールが使っている量を種類ごとに数える。`own` はこの実行のプール。
pub fn usage(root: &Path, own: Option<&Path>) -> Usage {
    let mut usage = Usage::default();
    for pool in pool::pools(root) {
        let bytes = GenerationStore::new(&pool).disk_bytes();
        if Some(pool.as_path()) == own {
            usage.own += bytes;
            continue;
        }
        match pool::kind(&pool) {
            Kind::Live => usage.others += bytes,
            Kind::Crashed => usage.crashed += bytes,
            Kind::Closed => usage.closed += bytes,
        }
    }
    usage
}

/// 整理の結果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trimmed {
    /// 消した世代の数。
    pub generations: usize,
    /// 整理のあとも上限を超えているか（守る世代だけで超えている・別のウィンドウが使っている・消せなかった）。
    pub over: bool,
}

struct PoolView {
    path: PathBuf,
    kind: Kind,
    is_own: bool,
    footprint: Footprint,
}

struct Plan {
    deletions: Vec<(PathBuf, String)>,
    over: bool,
    /// 計画の時点で実際に使っている量（残りの片付けのあと）。
    used: u64,
    /// 計画どおりに消したあとの、見積もった量。
    expected: u64,
}

/// 守る世代の名前。
fn protected(pool: &PoolView, now_ms: u64) -> Option<&str> {
    let newest = pool
        .footprint
        .generations
        .iter()
        .find(|g| g.problem.is_none())?;
    let keep = if pool.is_own {
        true
    } else if pool.kind == Kind::Crashed {
        // 時刻が読めない名前は、古いと言えないので守る
        newest
            .time_ms
            .is_none_or(|t| now_ms.saturating_sub(t) < CRASHED_KEEP_DAYS * DAY_MS)
    } else {
        false
    };
    keep.then_some(newest.id.as_str())
}

/// 世代を消すと空く量（自分だけが使う共有の中身と、世代のフォルダの中）。
fn freed(pool: usize, g: &GenerationFootprint, refs: &HashMap<(usize, &str), usize>) -> (u64, u64) {
    let exclusive: u64 = g
        .contents
        .iter()
        .filter(|(hash, _)| refs.get(&(pool, hash.as_str())).copied() == Some(1))
        .map(|(_, len)| len)
        .sum();
    (exclusive, exclusive + g.own_bytes)
}

fn plan(root: &Path, limits: &Limits, own: Option<&Path>, now_ms: u64) -> Plan {
    // まず量だけを数える（書き置きのたびに呼ばれる。収まっているときは、世代の中身を調べない）
    let mut found: Vec<(PathBuf, Kind, bool)> = Vec::new();
    let mut used = 0u64;
    for path in pool::pools(root) {
        let is_own = own == Some(path.as_path());
        // 自分のプールは、自分のロックで「使用中」になるので種類を聞かない
        let kind = if is_own {
            Kind::Closed
        } else {
            pool::kind(&path)
        };
        used += GenerationStore::new(&path).disk_bytes();
        found.push((path, kind, is_own));
    }
    let mut cap = limits.cap(root, used);
    if used <= cap {
        return Plan {
            deletions: Vec::new(),
            over: false,
            used,
            expected: used,
        };
    }
    // 世代を消す前に、落ちた書き込みの残りを片付ける（ロックを持たれているプール・動いているプールは飛ばす）。
    // 世代を消しても減らないので、見積もりが外れる原因になる
    let mut reclaimed = 0u64;
    for (path, kind, _) in &found {
        if *kind != Kind::Live {
            reclaimed += GenerationStore::new(path).reclaim_abandoned().unwrap_or(0);
        }
    }
    if reclaimed > 0 {
        used = found
            .iter()
            .map(|(path, _, _)| GenerationStore::new(path).disk_bytes())
            .sum();
        cap = limits.cap(root, used);
        if used <= cap {
            return Plan {
                deletions: Vec::new(),
                over: false,
                used,
                expected: used,
            };
        }
    }
    let mut pools: Vec<PoolView> = Vec::new();
    for (path, kind, is_own) in found {
        let Ok(footprint) = GenerationStore::new(&path).footprint() else {
            continue;
        };
        pools.push(PoolView {
            path,
            kind,
            is_own,
            footprint,
        });
    }
    // 共有の中身を、いくつの世代が使っているか（プールごと。共有は同じプールの中だけ）
    let mut refs: HashMap<(usize, &str), usize> = HashMap::new();
    for (i, pool) in pools.iter().enumerate() {
        for g in &pool.footprint.generations {
            for (hash, _) in &g.contents {
                *refs.entry((i, hash.as_str())).or_default() += 1;
            }
        }
    }
    // 消してよい世代を、古い順に
    let mut candidates: Vec<(usize, &GenerationFootprint)> = Vec::new();
    for (i, pool) in pools.iter().enumerate() {
        if pool.kind == Kind::Live {
            continue;
        }
        let keep = protected(pool, now_ms);
        candidates.extend(
            pool.footprint
                .generations
                .iter()
                .filter(|g| Some(g.id.as_str()) != keep)
                .map(|g| (i, g)),
        );
    }
    // 壊れた世代を先に（残すと、どの世代の中身も消せない）。そのあとは古い順
    candidates.sort_by(|a, b| {
        (a.1.problem.is_none(), &a.1.id, &pools[a.0].path).cmp(&(
            b.1.problem.is_none(),
            &b.1.id,
            &pools[b.0].path,
        ))
    });
    let mut chosen = vec![false; candidates.len()];
    let mut remaining = used;
    // 1 つ選ぶ: 使っている中身の数を減らし、空く量を引く
    fn pick<'a>(
        k: usize,
        pool: usize,
        g: &'a GenerationFootprint,
        freed: u64,
        chosen: &mut [bool],
        remaining: &mut u64,
        refs: &mut HashMap<(usize, &'a str), usize>,
    ) {
        chosen[k] = true;
        for (hash, _) in &g.contents {
            if let Some(n) = refs.get_mut(&(pool, hash.as_str())) {
                *n = n.saturating_sub(1);
            }
        }
        *remaining = remaining.saturating_sub(freed);
    }
    'fit: while remaining > cap {
        // 古い順に、消すと空く世代を消す（全部がほかの世代と共有の世代は、消しても空かないので飛ばす。壊れた世代は空く量が
        // 0 でも消す: 残ると、どの世代の中身も消せなくなる）
        let mut progressed = false;
        for k in 0..candidates.len() {
            if chosen[k] {
                continue;
            }
            let (pi, g) = candidates[k];
            let shared = !g.contents.is_empty();
            let (exclusive, total) = freed(pi, g, &refs);
            if g.problem.is_none() && ((shared && exclusive == 0) || total == 0) {
                continue;
            }
            pick(k, pi, g, total, &mut chosen, &mut remaining, &mut refs);
            progressed = true;
            if remaining <= cap {
                break 'fit;
            }
        }
        if progressed {
            continue;
        }
        // 空く世代が無いまま超えている（同じ中身の世代どうしが全部を持っている）: いちばん古い 1 つを消して、相方を空く世代にする
        match (0..candidates.len()).find(|k| !chosen[*k]) {
            Some(k) => {
                let (pi, g) = candidates[k];
                let (_, total) = freed(pi, g, &refs);
                pick(k, pi, g, total, &mut chosen, &mut remaining, &mut refs);
            }
            None => break,
        }
    }
    let deletions = candidates
        .iter()
        .zip(&chosen)
        .filter(|(_, c)| **c)
        .map(|((pi, g), _)| (pools[*pi].path.clone(), g.id.clone()))
        .collect();
    Plan {
        deletions,
        over: remaining > cap,
        used,
        expected: remaining,
    }
}

/// 合計が上限を超えていれば、まず落ちた書き込みの残りを片付け、それでも超えていれば古い世代から消して収める。世代を消せなかった
/// （別の書き手が置き場を使っている・権限）ものは飛ばし、次の機会にやり直す。消したあとに、実際の量を数え直して、収まっていなければ
/// もう 1 度（消せたものがあるあいだ。ただし前の回で実際の量が見積もりより減っていなければ、見積もりが外れているので消さない）。
pub fn enforce(root: &Path, limits: &Limits, own: Option<&Path>, now_ms: u64) -> Trimmed {
    let mut report = Trimmed::default();
    // 前の回の、計画どおりに消したあとの見積もり
    let mut expected: Option<u64> = None;
    loop {
        let plan = plan(root, limits, own, now_ms);
        report.over = plan.over;
        if plan.deletions.is_empty() {
            break;
        }
        if expected.is_some_and(|e| plan.used > e) {
            // 世代を消したのに、見積もったほど量が減っていない（消しても空かないものが残っている）。これ以上は消さない
            report.over = true;
            break;
        }
        expected = Some(plan.expected);
        let mut removed = 0;
        let mut touched: Vec<PathBuf> = Vec::new();
        for (pool, id) in &plan.deletions {
            if GenerationStore::new(pool).remove_generation(id).is_ok() {
                removed += 1;
                if !touched.contains(pool) {
                    touched.push(pool.clone());
                }
            }
        }
        // 世代が無くなったプールは（この実行のものを除いて）フォルダごと消す
        for pool in touched {
            if Some(pool.as_path()) != own
                && GenerationStore::new(&pool)
                    .list()
                    .is_ok_and(|g| g.is_empty())
            {
                let _ = std::fs::remove_dir_all(&pool);
            }
        }
        report.generations += removed;
        if removed == 0 {
            // 消せなかった。収まっていない印のまま終える
            report.over = true;
            break;
        }
    }
    report
}

