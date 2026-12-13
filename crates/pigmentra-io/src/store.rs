use crate::atomic::{
    is_busy, is_leftover_name, pending_name, retry_busy, retry_busy_within, BUSY_BUDGET,
};
use crate::{
    check, is_hash,
    package::{file_digest, release_at, Limits, Package},
    Error, Project, Result,
};

fn conflict(ok: bool, reason: impl Into<String>) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::SaveConflict(reason.into()))
    }
}
use std::{
    cmp::Ordering as Cmp,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
/// 保存先の名前の終わり（大文字小文字は問わない）。
const EXTENSION: &str = ".pgt";
/// 退避の保持数の上限（設定が受ける上限。保存そのものはこれを超える数も受ける）。
pub const MAX_BACKUPS_TO_KEEP: u32 = 1000;
/// 上書きで置き換えた前の版（退避）をいくつ残すか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackupKeep {
    /// すべて残す（消さない）。
    #[default]
    All,
    /// 新しい順にこの数だけ残す。今回の退避も数に入り、必ず残る。0 は退避しない（すでにある退避は消さない）。
    Count(u32),
}
/// 保存の段（`SaveTarget::save_with_progress` が各段の始めに知らせる。進み具合の表示のため）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SaveStage {
    /// 全エントリの長さと SHA-256 を数える（manifest を作る）。
    Counting,
    /// 一時ファイルへ流して書く。
    Writing,
    /// 書いた一時ファイルを読み直して確かめる。
    Verifying,
    /// 前の版を退避して、保存先へ 1 回の置換で確定する。
    Replacing,
}
impl SaveStage {
    /// 段の数。
    pub const COUNT: usize = 4;
    /// 0 から数えた段の番号（`COUNT` 未満）。
    pub fn index(self) -> usize {
        self as usize
    }
}
/// 保存の結果。置換で確定した後の整理が一部失敗しても保存は成功のままで、理由を `prune_failures` に載せる。
#[derive(Debug)]
pub struct SaveReport {
    /// 保存した版の印。
    pub stamp: FileStamp,
    /// 保存したプロジェクト（中身は書いたファイルから読む。次の保存・書き置きは、変わらないエントリをこのファイルから写す）。
    pub project: Option<Project>,
    /// 今回退避した前の版（新規の保存と、退避しない設定では作らない）。
    pub backup: Option<PathBuf>,
    /// 保持数を超えた古い退避のうち消せなかったもの（退避のフォルダーを読めなかったときは、そのフォルダー）。
    pub prune_failures: Vec<PruneFailure>,
}
/// 消せなかった退避と理由。
#[derive(Debug)]
pub struct PruneFailure {
    pub path: PathBuf,
    pub error: io::Error,
}
/// 退避のフォルダーの名前の終わり（元のファイルの名前に続く）。
const BACKUP_FOLDER_SUFFIX: &str = "-backups~";
/// 退避のフォルダー（保存先と同じフォルダーの `<ファイル名>-backups~`）。
pub fn backup_folder(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    path.with_file_name(format!("{name}{BACKUP_FOLDER_SUFFIX}"))
}
/// 退避のフォルダーの中の退避（`backups` が挙げる形の名前のファイル）なら、退避した元のファイル（退避のフォルダーと同じ場所の
/// `<ファイル名>`。元のファイルが今あるかは見ない）。退避でなければ None: 利用者が名前を変えて置いたファイル・フォルダーの名前が
/// 合わないもの・別のファイルの退避の名前のもの。退避は元のファイルの前の版なので、元のファイルからの相対の参照（view.json のモデルの
/// 場所など）は元のファイルの場所から解く。
pub fn backup_origin(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let folder = path.parent()?;
    let owner = folder
        .file_name()?
        .to_str()?
        .strip_suffix(BACKUP_FOLDER_SUFFIX)?;
    // 元のファイルの名前は保存先の決まり（.pgt で終わる。大文字小文字は問わない）に合う
    if owner.len() <= EXTENSION.len()
        || !owner.as_bytes()[owner.len() - EXTENSION.len()..]
            .eq_ignore_ascii_case(EXTENSION.as_bytes())
    {
        return None;
    }
    let stem = Path::new(owner).file_stem()?.to_str()?;
    let legacy = name.strip_suffix(EXTENSION).is_some_and(is_hash);
    (parse_stamped(stem, name).is_some() || legacy).then(|| folder.with_file_name(owner))
}
/// 保存が退避した版（新しい順）。名前が `<名前>-<UTC の時刻>.pgt` の形のものと、以前の版が SHA-256 名で残したもの
/// （時刻の名前の後ろに、互いは更新時刻の順）だけで、利用者が名前を変えて残したファイルは含めない（整理の対象にもしない）。
pub fn backups(path: &Path) -> io::Result<Vec<PathBuf>> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    Ok(list_backups(&backup_folder(path), &stem)?
        .into_iter()
        .map(|b| b.path)
        .collect())
}
/// 開いた・保存した時点のファイルの印。外からの書き換えは内容（`sha256`・`length`）で見分け、
/// 更新時刻だけが変わった（touch・同期ツール）ものは書き換えとして扱わない（`same_content`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub sha256: String,
    pub length: u64,
    pub modified: SystemTime,
}
impl FileStamp {
    /// 内容が同じか（更新時刻は見ない）。保存の「外で変更されていないか」の判定はこちら。
    fn same_content(&self, other: &Self) -> bool {
        self.sha256 == other.sha256 && self.length == other.length
    }
}
/// 開いた時点の印を持つ保存先。前の版を退避し、検証済み一時ファイルから一度だけ置換する。
/// 同じ保存先への保存は OS のロックで 1 つずつ（残ったロックのファイルは邪魔にならない）。置換の後の失敗は失敗として
/// 返すが、新しい版は確定していて `stamp()` も新しい版になる。
///
/// 複製できる（持つのは保存先の名前と開いた・保存した時の印だけ）: 別のスレッドで保存するとき、元は呼び手に残したまま複製を渡し、
/// 保存した後の印は戻ってきた複製で置き換える。保存のスレッドが結果を返さずに止まったときは、元の印が古いまま残るので、
/// 次の保存は外からの書き換えとして断る（印を取り違えて上書きしない）。
#[derive(Clone, Debug)]
pub struct SaveTarget {
    path: PathBuf,
    expected: Option<FileStamp>,
}
impl SaveTarget {
    /// 既定の予算の上限（`Limits::default`）で開く。
    pub fn open(path: impl AsRef<Path>) -> Result<(Project, Self)> {
        Self::open_within(path, &Limits::default())
    }
    /// 上限（設定の予算から）を渡して開く。ファイルは流して読み（全エントリを確かめる）、正本の画素はメモリに読まない。
    pub fn open_within(path: impl AsRef<Path>, limits: &Limits) -> Result<(Project, Self)> {
        let path = path.as_ref().to_path_buf();
        // 先にプロジェクトとして読んで確かめ（壊れた・大きすぎるファイルは、全体のハッシュを数える前に断る）、それから印を数える。
        // 読む間に書き換えられていないことは、長さと更新時刻で見る
        let before = fs::symlink_metadata(&path)?;
        let p = Project::open(&path, limits)?;
        let stamp = read_stamp(&path)?;
        conflict(
            before.len() == stamp.length && before.modified()? == stamp.modified,
            "読み込み中にファイルが変更されました",
        )?;
        Ok((
            p,
            Self {
                path,
                expected: Some(stamp),
            },
        ))
    }
    /// 新規の保存先。名前が `.pgt` で終わっていなければ断る（フォルダーは保存のときに、なければ作る）。
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        check_name(&path)?;
        conflict(
            absent(&path)?,
            "保存先が既にあります。上書きにはopenで印を取得してください",
        )?;
        Ok(Self {
            path,
            expected: None,
        })
    }
    pub fn stamp(&self) -> Option<&FileStamp> {
        self.expected.as_ref()
    }
    /// すべての退避を残して保存する（`save_with(project, BackupKeep::All)` の印だけ）。
    pub fn save(&mut self, project: &Project) -> Result<FileStamp> {
        self.save_with(project, BackupKeep::All).map(|r| r.stamp)
    }
    /// 退避の保持数を決めて保存する。整理は置換で確定した後だけ、保持数を超えた古い退避を消し、消せなくても保存は成功のまま
    /// （`SaveReport::prune_failures`）。
    pub fn save_with(&mut self, project: &Project, keep: BackupKeep) -> Result<SaveReport> {
        self.save_with_progress(project, keep, &mut |_| {})
    }
    /// `save_with` の、段の始まりを知らせる形（別のスレッドで保存して、進み具合を出すため）。`progress` は保存を動かしているスレッドで、
    /// 各段の始めに 1 度ずつ呼ばれる（段の順は [`SaveStage`]。失敗した保存は、そこまでの段だけ）。
    pub fn save_with_progress(
        &mut self,
        project: &Project,
        keep: BackupKeep,
        progress: &mut dyn FnMut(SaveStage),
    ) -> Result<SaveReport> {
        progress(SaveStage::Counting);
        self.save_core(
            project,
            keep,
            &mut Seams {
                try_lock: &mut File::try_lock,
                move_new: &mut move_without_replacing,
                remove: &mut remove_file,
                phase: &mut |name| {
                    match name {
                        "memory-verified" => progress(SaveStage::Writing),
                        "flushed" => progress(SaveStage::Verifying),
                        "disk-verified" => progress(SaveStage::Replacing),
                        _ => {}
                    }
                    Ok(())
                },
                rename: &mut rename_file,
                busy: &is_busy,
                sleep: &mut std::thread::sleep,
            },
        )
    }
    #[doc(hidden)]
    pub fn save_core(
        &mut self,
        project: &Project,
        keep: BackupKeep,
        seams: &mut Seams<'_>,
    ) -> Result<SaveReport> {
        check_name(&self.path)?;
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = self
            .path
            .file_name()
            .ok_or_else(|| Error::InvalidData("保存先がファイルではありません".into()))?
            .to_string_lossy();
        let stem = self
            .path
            .file_stem()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        // 中身はディスクに触る前に数えて確かめる（1 回目: 全エントリの長さと SHA-256、作る正本は読み手で読み直す。不正な中身のために
        // フォルダーを作ったり、ロックを持ったりしない）
        let plan = project.original.plan()?;
        (seams.phase)("memory-verified")?;
        // 新規の保存先のフォルダーは、なければ作る。このあとの失敗で、作ったフォルダーは空なら消す（ロックより後に手放す順）
        let mut created = match &self.expected {
            None => CreatedDirs::make(parent)?,
            Some(_) => {
                conflict(
                    parent.exists(),
                    "保存先が外部で消されています。上書きしません",
                )?;
                CreatedDirs::default()
            }
        };
        let lock = SaveLock::acquire_with(
            parent.join(format!(".{name}.save.lock~")),
            &mut *seams.try_lock,
            |_| {},
        )?;
        self.check_expected()?;
        // 排他ロックを持てたなら、この保存先へ保存している者は他にいない: 前の保存が強制終了などで残した一時ファイルは誰のものでも
        // ないので、自分の一時ファイルを作る前に片付ける（退避の置き場の分は、退避を作るときに）
        if lock.exclusive {
            sweep_leftovers(parent, &name);
        }
        let mut pending = Pending::create(parent.join(pending_name(&name)))?;
        // 2 回目: 流して書く（ファイル全体をメモリに組まない）
        let f = pending.file.take().expect("作ったばかり");
        let mut out = io::BufWriter::with_capacity(1 << 20, f);
        project.original.write_with(&plan, &mut out)?;
        let f = out.into_inner().map_err(|e| e.into_error())?;
        f.sync_all()?;
        drop(f);
        (seams.phase)("flushed")?;
        // 書いたものを読み直して確かめる（全エントリの長さ・CRC・SHA-256、manifest が書こうとしたものと同じこと、プロジェクトとして
        // 読めること）。ファイル全体の印と、エントリごとの確かめは互いに独立なので、並べて読む（断る理由の順は今までと同じ: 印が先）
        let keep_in_memory = crate::package::Thresholds::current().keep_in_memory;
        let (opened, stamped) = rayon::join(
            || Package::open_keeping(&pending.path, &Limits::unbounded(), keep_in_memory),
            || read_stamp(&pending.path),
        );
        let new_stamp = stamped?;
        let written = opened?;
        conflict(
            written.read_manifest() == Some(&plan.manifest[..]),
            "一時ファイルの内容が変化しました",
        )?;
        let saved = project.rehomed(written)?;
        (seams.phase)("disk-verified")?;
        // 前の版（退避する版）。置き場が塞がれていたら、保存先に触る前に断る。保存先の周りの事情なので、プロジェクトのデータの不正
        // （InvalidData）ではなく SaveConflict で、画面が言い分けられるようにする。退避しない設定では置き場に触らない
        let mut to_back_up = None;
        if let Some(expected) = &self.expected {
            if keep != BackupKeep::Count(0) {
                let folder = parent.join(format!("{name}{BACKUP_FOLDER_SUFFIX}"));
                check_backup_folder(&folder)?;
                // 退避の置き場に残った、強制終了された保存の一時ファイル。置き場に触れるのは、退避を作る保存だけ
                if lock.exclusive {
                    sweep_backup_leftovers(&folder, &name);
                }
                to_back_up = Some((folder, expected.clone()));
            }
        }
        (seams.phase)("before-replace")?;
        // 置き換える直前に、保存先が開いた・保存した時の中身のままかを確かめる。退避するなら、退避へ写しながら数えて確かめる（大きな
        // ファイルを 2 度読まない）。退避は置換の直前に作る（置換に失敗したら、作った退避は消す。途中で止まった保存が退避を溜めない）
        let backup = match to_back_up {
            Some((folder, previous)) => {
                present(&self.path)?;
                Some(Backup::make(
                    &folder, &name, &stem, &self.path, &previous, seams,
                )?)
            }
            None => {
                self.check_expected()?;
                None
            }
        };
        (seams.phase)("backed-up")?;
        // 一時ファイルの隠し属性（Windows）を、移す直前に外す（付けたまま移すと、保存した .pgt が隠しファイルになる）
        show(&pending.path)?;
        match &self.expected {
            // 上書きが目的なので、置き換える移動。削除してから移動する代替手順は使わない。置換の失敗時は元を残す。Windows では、同期・
            // ウイルス対策・Unity の取り込みが保存先や一時ファイルを一時的に掴んでいると失敗するので、短くやり直す（`replace_file`）
            Some(_) => replace_file(&pending.path, &self.path, seams)?,
            // 新規の保存先は、置き換えない移動。最後の確かめから移動までの間に外から作られたものを上書きしない
            None => match retry_busy(seams.busy, &mut *seams.sleep, || {
                (seams.move_new)(&pending.path, &self.path)
            })? {
                Moved::Done => {}
                Moved::Occupied => return Err(occupied()),
                // 置き換えない移動の使えないファイルシステム。確かめ直してから置き換える移動に落とす（その間に作られる競合は
                // 防げない。ロックの使えない場所で排他なしに続けるのと同じ考え方）
                Moved::Unsupported => {
                    conflict(absent(&self.path)?, occupied_reason())?;
                    retry_busy(seams.busy, &mut *seams.sleep, || {
                        (seams.rename)(&pending.path, &self.path)
                    })?;
                }
            },
        }
        // 一時ファイルの名前は `pending` の後始末が最後に消す（移動で無くなっていれば何もしない。リンクで移して元の名前を
        // 消せなかったときは、保存先と同じ実体を指す隠しファイルをここで消し直す）
        created.keep();
        let backup = backup.map(Backup::keep);
        self.expected = Some(new_stamp.clone());
        // 置換の後に失敗しても新しい版は確定している（印も新しい）。呼び出し側へは失敗として返し、
        // 次の保存は新しい印のまま衝突せずに通る。ロックと一時ファイルの後始末はここを抜けても働く
        (seams.phase)("after-replace")?;
        // 整理は確定した後だけ。今回の退避は数に入れて必ず残し、消せなくても保存は成功のまま理由を返す
        let prune_failures = match (keep, &backup) {
            (BackupKeep::Count(n), Some(made)) if n > 0 => {
                prune(&stem, n, made, &mut *seams.remove)
            }
            _ => Vec::new(),
        };
        Ok(SaveReport {
            stamp: new_stamp,
            project: Some(saved.moved_to(&self.path)),
            backup,
            prune_failures,
        })
    }
    fn check_expected(&self) -> Result<()> {
        match &self.expected {
            Some(want) => {
                let actual = read_target(&self.path)?;
                conflict(
                    actual.same_content(want),
                    "保存先が外部で変更されています。上書きしません",
                )
            }
            None => conflict(absent(&self.path)?, occupied_reason()),
        }
    }
}
/// 保存の外との接点。本物は `save_with` が組む。試験が差し込む口は、ロックの使えないファイルシステム・置き換えない移動の使えない
/// ファイルシステムと外から先に作られる競合・消せない退避・各段での失敗。
#[doc(hidden)]
pub struct Seams<'a> {
    pub try_lock: &'a mut dyn FnMut(&File) -> std::result::Result<(), TryLockError>,
    /// 置き換えない移動（新規の保存先と、退避の最終の名前への移動）。
    pub move_new: &'a mut dyn FnMut(&Path, &Path) -> io::Result<Moved>,
    pub remove: &'a mut dyn FnMut(&Path) -> io::Result<()>,
    pub phase: &'a mut dyn FnMut(&str) -> Result<()>,
    /// 置き換える移動（既にある保存先の上書き）。試験が、共有違反などの失敗を差し込む。
    pub rename: &'a mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    /// 置き換えのやり直しに値する失敗か（本物は Windows の共有違反・アクセス拒否だけ）。
    pub busy: &'a dyn Fn(&io::Error) -> bool,
    /// やり直しの間の待ち（試験は待たずに記録する）。
    pub sleep: &'a mut dyn FnMut(Duration),
}
fn occupied_reason() -> &'static str {
    "新規保存先が外部で作られました。上書きしません"
}
fn occupied() -> Error {
    Error::SaveConflict(occupied_reason().into())
}
/// 保存先の名前が `.pgt` で終わる（大文字小文字は問わず、名前の部分が空でない）ことを確かめる。
fn check_name(path: &Path) -> Result<()> {
    let ok = path.file_name().is_some_and(|n| {
        let n = n.to_string_lossy();
        let n = n.as_bytes();
        n.len() > EXTENSION.len()
            && n[n.len() - EXTENSION.len()..].eq_ignore_ascii_case(EXTENSION.as_bytes())
    });
    conflict(ok, "保存先の名前が .pgt で終わっていません")
}
#[doc(hidden)]
pub fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        // 先に消されていた（同じ目的の別の整理など）なら、消せたのと同じ
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
/// 置き換える移動（保存先が既にあれば置き換える）。
#[doc(hidden)]
pub fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}
/// 保存の一時ファイル・ロックを作る開き方に、隠し属性（Windows）を付ける。Windows は先頭の '.' では隠れない。付けたまま `rename` すると
/// 保存した .pgt が隠しファイルになるので、移す前に [`show`] で外す。Unix は先頭の '.' で足りる。
fn hide(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(windows)]
    {
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        std::os::windows::fs::OpenOptionsExt::attributes(options, FILE_ATTRIBUTE_HIDDEN);
    }
    options
}
/// [`hide`] で作った一時ファイルの隠し属性を外す（普通の新しいファイルと同じ、アーカイブの印だけにする。Windows のみ）。
#[cfg(windows)]
fn show(path: &Path) -> Result<()> {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetFileAttributesW(file: *const u16, attributes: u32) -> i32;
    }
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
    let wide = wide(path)?;
    // SAFETY: NUL で終わる UTF-16 で、呼び出しの間生きている
    if unsafe { SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_ARCHIVE) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
#[cfg(not(windows))]
fn show(_: &Path) -> Result<()> {
    Ok(())
}
/// 置換が共有違反のとき、自分のハンドルを手放す前に、手放さずに待つ合計（[`BUSY_BUDGET`] の内側）。NTFS では、外のツール（ウイルス対策・
/// 同期のツール・Unity の取り込み）が掴んでいるのが普通の原因で、自分のハンドルは置換を妨げない。たいていはこの間に手放されるので、
/// 手放さずに通れば、保存前のプロジェクトの写しは読めたまま残る。
#[doc(hidden)]
pub const RELEASE_AFTER: Duration = Duration::from_millis(300);
/// 一時ファイルを保存先へ置き換えて移す。共有違反・アクセス拒否のあいだは短くやり直す（[`retry_busy`]）。[`RELEASE_AFTER`] たっても通ら
/// ないときだけ、このプロセスが開いている保存先のハンドル（開いた .pgt の位置読み）を手放して、残りの待ちでやり直す: 置き換えの規則が
/// POSIX でないファイルシステム（FAT・exFAT・一部のネットワーク）は、開いているファイルを置き換えられないので、自分のハンドルが原因の
/// ことがある（NTFS と Unix は開いたままでも通る）。外のツールが長く掴んでいるだけのときも、手放してから通れば同じ結果になる（原因を
/// 見分けられない）。置き換えられなければ掴み直す。置き換えられたら手放したまま（古い版の写しは、読もうとすると断る）。
fn replace_file(from: &Path, to: &Path, seams: &mut Seams<'_>) -> io::Result<()> {
    let busy = seams.busy;
    let rename = &mut *seams.rename;
    match retry_busy_within(RELEASE_AFTER, busy, &mut *seams.sleep, || rename(from, to)) {
        Err(e) if busy(&e) => {
            let released = release_at(to);
            let result =
                retry_busy_within(BUSY_BUDGET - RELEASE_AFTER, busy, &mut *seams.sleep, || {
                    rename(from, to)
                });
            if result.is_err() {
                released.reacquire();
            }
            result
        }
        other => other,
    }
}
/// `folder` の中の、この保存先の一時ファイルの残り（強制終了された保存が残したもの）を消す。誰も保存していないと確かめた（保存先の排他
/// ロックを持っている）ときだけ呼ぶ。普通のファイルだけで、リンク・フォルダーには触らない。消せなくても無視する（次の保存でやり直す）。
fn sweep_leftovers(folder: &Path, name: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let found = entry.file_name();
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if is_file && found.to_str().is_some_and(|f| is_leftover_name(name, f)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}
/// 退避の置き場の中の、この保存先の一時ファイルの残りを消す（[`sweep_leftovers`]）。置き場が本物のフォルダーのときだけ: リンクの先や
/// 普通のファイルには触らない（`check_backup_folder` で断る形。確かめてから開くまでの間に差し替えられた場合も、ここで見直す）。
fn sweep_backup_leftovers(folder: &Path, name: &str) {
    if fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir()) {
        sweep_leftovers(folder, name);
    }
}
/// 新規の保存で作ったフォルダー（浅い方から）。保存が確定しなかったときは、空のまま残っているものだけを深い方から消す
/// （中に何かが入っていれば消さない）。もとからあったフォルダーには触らない。
#[derive(Default)]
struct CreatedDirs(Vec<PathBuf>);
impl CreatedDirs {
    /// 無いフォルダーを 1 段ずつ作る。作る途中で失敗したら、作った分は消える。
    fn make(dir: &Path) -> Result<Self> {
        let mut missing = Vec::new();
        let mut at = dir;
        while !at.as_os_str().is_empty() {
            match fs::symlink_metadata(at) {
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    missing.push(at.to_path_buf());
                    match at.parent() {
                        Some(up) => at = up,
                        None => break,
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        let mut created = Self::default();
        for d in missing.into_iter().rev() {
            match fs::create_dir(&d) {
                Ok(()) => created.0.push(d),
                // 間に別の保存が作った。それは自分が作ったものではない
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(created)
    }
    fn keep(&mut self) {
        self.0.clear();
    }
}
impl Drop for CreatedDirs {
    fn drop(&mut self) {
        for d in self.0.drain(..).rev() {
            let _ = fs::remove_dir(d);
        }
    }
}
/// 前の版の置き場が、使えない形（普通のファイル・シンボリックリンク）で塞がれていないか。
fn check_backup_folder(folder: &Path) -> Result<()> {
    match fs::symlink_metadata(folder) {
        Ok(m) if m.file_type().is_symlink() => {
            conflict(false, "バックアップ先がシンボリックリンクです")
        }
        Ok(m) => conflict(m.is_dir(), "バックアップ先がフォルダーではありません"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
/// 作った退避。`keep` で確定するまでは、落ちた保存の分として（作ったフォルダーごと）消える。
///
/// 写しは一時の名前（`.{名前}.{pid}-{通し番号}.pending~`）へ書いて同期し、検証してから最終の名前へ移す（保存の一時ファイルと同じ形）。
/// 保存が強制終了されて（`Drop` が走らない）切れた写しが残っても、一時の名前なので退避として数えられず（整理は名前の形だけで数える）、
/// 次の保存の前に片付く（`sweep_backup_leftovers`）。退避は、保存先とは独立したバイト列の写し。
struct Backup {
    temp: Option<PathBuf>,
    path: Option<PathBuf>,
    created_folder: Option<PathBuf>,
}
impl Backup {
    /// 前の版（`source` の今の中身。`expected` と同じ中身であること）を、一時のファイルへ流して写し、新しい名前へ移す（同じ名前が先に
    /// あれば、別の名前でやり直す）。写しながら数えた中身が `expected` と違えば、外部の変更として断る（写しは消す）。
    fn make(
        folder: &Path,
        name: &str,
        stem: &str,
        source: &Path,
        expected: &FileStamp,
        seams: &mut Seams<'_>,
    ) -> Result<Self> {
        let created = match fs::create_dir(folder) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
            Err(e) => return Err(e.into()),
        };
        let mut backup = Self {
            temp: None,
            path: None,
            created_folder: created.then(|| folder.to_path_buf()),
        };
        // 作る間に置き場がリンクやファイルに替えられていないか
        check_backup_folder(folder)?;
        let temp = folder.join(pending_name(name));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        let f = hide(&mut options).open(&temp)?;
        backup.temp = Some(temp.clone());
        let mut from = io::BufReader::with_capacity(1 << 20, File::open(source)?);
        let mut to = io::BufWriter::with_capacity(1 << 20, f);
        let mut sha = <sha2::Sha256 as sha2::Digest>::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut length = 0u64;
        loop {
            let n = match from.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            sha2::Digest::update(&mut sha, &buf[..n]);
            to.write_all(&buf[..n])?;
            length += n as u64;
        }
        let f = to.into_inner().map_err(|e| e.into_error())?;
        f.sync_all()?;
        drop(f);
        conflict(
            length == expected.length
                && format!("{:x}", sha2::Digest::finalize(sha)) == expected.sha256,
            "保存先が外部で変更されています",
        )?;
        (seams.phase)("backup-copied")?;
        show(&temp)?;
        for _ in 0..BACKUP_NAME_ATTEMPTS {
            let path = folder.join(backup_name(folder, stem, SystemTime::now())?);
            // 置き換えない移動: 同じ名前が先にあれば（別のプロセスが同じ時刻に作った）断られるので、別の名前でやり直す
            let moved = retry_busy(seams.busy, &mut *seams.sleep, || {
                (seams.move_new)(&temp, &path)
            })?;
            let done = match moved {
                Moved::Done => true,
                Moved::Occupied => false,
                // 置き換えない移動の使えないファイルシステム。確かめ直してから移す
                Moved::Unsupported if absent(&path)? => {
                    retry_busy(seams.busy, &mut *seams.sleep, || {
                        (seams.rename)(&temp, &path)
                    })?;
                    true
                }
                Moved::Unsupported => false,
            };
            if done {
                backup.path = Some(path);
                return Ok(backup);
            }
        }
        Err(Error::SaveConflict("退避の名前を決められません".into()))
    }
    fn keep(mut self) -> PathBuf {
        self.created_folder = None;
        self.path.take().expect("作ってある")
    }
}
impl Drop for Backup {
    fn drop(&mut self) {
        // 一時の名前は、移した後なら無い（リンクで移して元の名前を消せなかったときは、ここで消し直す）
        if let Some(temp) = self.temp.take() {
            let _ = fs::remove_file(temp);
        }
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
        if let Some(folder) = self.created_folder.take() {
            let _ = fs::remove_dir(folder);
        }
    }
}
/// 退避の名前を決めるやり直しの回数（同じ名前に当たるのは、別のプロセスが同じ時刻に作ったときだけ）。
const BACKUP_NAME_ATTEMPTS: usize = 16;
/// 時刻の名前の時刻の部分の長さ（`yyyyMMddTHHmmssfffZ`）。
const STAMP_LEN: usize = 19;
/// 退避のフォルダーの中にある、この文書の退避。
struct Found {
    path: PathBuf,
    /// 時刻の名前なら（時刻、下線の数）。以前の版の SHA-256 名なら None。
    stamp: Option<(String, usize)>,
    modified: SystemTime,
}
/// `<名前>-<時刻>[_…].pgt` の（時刻、下線の数）。時刻は固定の幅の数字なので、文字列の順が時刻の順。
fn parse_stamped(stem: &str, name: &str) -> Option<(String, usize)> {
    let middle = name
        .strip_prefix(stem)?
        .strip_prefix('-')?
        .strip_suffix(EXTENSION)?;
    let (stamp, rest) = (middle.get(..STAMP_LEN)?, middle.get(STAMP_LEN..)?);
    let b = stamp.as_bytes();
    let ok = b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'T'
        && b[9..18].iter().all(u8::is_ascii_digit)
        && b[18] == b'Z'
        && rest.bytes().all(|c| c == b'_');
    ok.then(|| (stamp.to_owned(), rest.len()))
}
/// この文書の退避を新しい順に。フォルダーが無ければ空。普通のファイルだけ（フォルダー・リンクは含めない）。
fn list_backups(folder: &Path, stem: &str) -> io::Result<Vec<Found>> {
    let entries = match fs::read_dir(folder) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let is_file = match entry.file_type() {
            Ok(kind) => kind.is_file(),
            // 読む間に別のプロセス（Unity 版の整理など）が消した
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|_| is_file) else {
            continue;
        };
        let stamp = parse_stamped(stem, name);
        let legacy = name.strip_suffix(EXTENSION).is_some_and(is_hash);
        if stamp.is_none() && !legacy {
            continue;
        }
        // 更新時刻は、時刻の名前を持たない以前の退避の順にだけ使う
        let modified = match stamp {
            Some(_) => UNIX_EPOCH,
            None => entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH),
        };
        found.push(Found {
            path: entry.path(),
            stamp,
            modified,
        });
    }
    found.sort_by(|a, b| {
        let by_name = || b.path.file_name().cmp(&a.path.file_name());
        match (&a.stamp, &b.stamp) {
            (Some(x), Some(y)) => y.cmp(x).then_with(by_name),
            (Some(_), None) => Cmp::Less,
            (None, Some(_)) => Cmp::Greater,
            (None, None) => b.modified.cmp(&a.modified).then_with(by_name),
        }
    });
    Ok(found)
}
/// 新しい退避の名前 `<名前>-<UTC の時刻（ミリ秒）>.pgt`。すでにある退避と並べたとき必ず最後（最新）になるようにする:
/// 同じ時刻の版があればいちばん多い下線より 1 つ多い下線を付け、時計が戻っていてもいちばん新しい版の時刻に下線を足す
/// （整理で古い版を消した後に同じ名前を使い直したり、新しい版が古い版より前に並んだりしない）。
#[doc(hidden)]
pub fn backup_name(folder: &Path, stem: &str, now: SystemTime) -> io::Result<String> {
    let now = stamp_of(now);
    let latest = list_backups(folder, stem)?
        .into_iter()
        .filter_map(|b| b.stamp)
        .max();
    let (stamp, underscores) = match latest {
        Some((stamp, n)) if stamp >= now => (stamp, n + 1),
        _ => (now, 0),
    };
    Ok(format!(
        "{stem}-{stamp}{}{EXTENSION}",
        "_".repeat(underscores)
    ))
}
/// `yyyyMMddTHHmmssfffZ`（UTC）。
#[doc(hidden)]
pub fn stamp_of(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, secs) = ((since.as_secs() / 86_400) as i64, since.as_secs() % 86_400);
    // 暦（グレゴリオ暦の、1970-01-01 からの日数から年月日へ）
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}{:03}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60,
        since.subsec_millis()
    )
}
/// 保持数を超えた古い退避を消す（新しい順に、今回の退避を除いて `keep - 1` 件を残す）。消せなかったものと理由を返す。
#[doc(hidden)]
pub fn prune(
    stem: &str,
    keep: u32,
    just_made: &Path,
    remove: &mut dyn FnMut(&Path) -> io::Result<()>,
) -> Vec<PruneFailure> {
    let folder = just_made.parent().unwrap_or(Path::new("."));
    let found = match list_backups(folder, stem) {
        Ok(found) => found,
        Err(error) => {
            return vec![PruneFailure {
                path: folder.to_path_buf(),
                error,
            }]
        }
    };
    found
        .into_iter()
        .filter(|b| b.path != just_made)
        .skip(keep.saturating_sub(1) as usize)
        .filter_map(|b| {
            remove(&b.path).err().map(|error| PruneFailure {
                path: b.path,
                error,
            })
        })
        .collect()
}
/// 置き換えない移動の結果。
#[derive(Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Moved {
    Done,
    /// 移動先に何かがある（何も変えていない）。
    Occupied,
    /// このファイルシステムでは置き換えない移動ができない（何も変えていない）。Windows の `MoveFileExW` は
    /// どのファイルシステムでも使えるので、Windows では本物は返さない（試験が差し込む）。
    #[cfg_attr(windows, allow(dead_code))]
    Unsupported,
}
/// `from` を `to` へ、すでに `to` があれば置き換えずに移す（あれば `Occupied`）。確かめてから移すのではなく、移す操作そのものが
/// 断る。Linux（glibc）は `renameat2` の RENAME_NOREPLACE、それが使えない・ほかの Unix は `hard_link` してから `from` を消す
/// （どちらも、ある名前を作らずに断る）。Windows は `MoveFileExW` を置き換えのフラグなしで呼ぶ。どれも使えない
/// ファイルシステムは `Unsupported`（呼ぶ側が確かめ直して移す）。
#[cfg(unix)]
#[doc(hidden)]
pub fn move_without_replacing(from: &Path, to: &Path) -> io::Result<Moved> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    match rename_noreplace(from, to) {
        Ok(()) => return Ok(Moved::Done),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(Moved::Occupied),
        // フラグを知らないカーネル・ファイルシステム（ENOSYS・EINVAL・EOPNOTSUPP）。リンクに落とす
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
            ) => {}
        Err(e) => return Err(e),
    }
    link_then_unlink(from, to)
}
/// `hard_link` は移動先が先にあれば断る（作る操作そのものが断る）。元（か移動先のフォルダー）が無いのは本当の失敗なので `Err`（`Unsupported` にすると、
/// 置き換えない移動の失敗として見えず、呼ぶ側が確かめ直してから置き換える移動へ進んで、同じ失敗がそちらで返る）。そのほかの、リンクを作れない場所は
/// `Unsupported`（本当の失敗は、呼ぶ側の置き換える移動が同じ形で返す）。リンクを作れたら元の名前を消す。消せなくても、確定した保存は戻さず `Done` を返す
/// （元の名前は保存先と同じ実体を指す。呼ぶ側の `Pending` が最後に消し直す）。
#[cfg(unix)]
fn link_then_unlink(from: &Path, to: &Path) -> io::Result<Moved> {
    link_then_unlink_with(from, to, &mut remove_file)
}
#[cfg(unix)]
fn link_then_unlink_with(
    from: &Path,
    to: &Path,
    remove: &mut dyn FnMut(&Path) -> io::Result<()>,
) -> io::Result<Moved> {
    match fs::hard_link(from, to) {
        Ok(()) => {
            let _ = remove(from);
            Ok(Moved::Done)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(Moved::Occupied),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(e),
        Err(_) => Ok(Moved::Unsupported),
    }
}
#[cfg(all(unix, target_os = "linux", target_env = "gnu"))]
fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    extern "C" {
        fn renameat2(
            old_dir: i32,
            old: *const std::ffi::c_char,
            new_dir: i32,
            new: *const std::ffi::c_char,
            flags: u32,
        ) -> i32;
    }
    const AT_FDCWD: i32 = -100;
    const RENAME_NOREPLACE: u32 = 1;
    let cstr = |p: &Path| {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    };
    let (from, to) = (cstr(from)?, cstr(to)?);
    // SAFETY: どちらも NUL で終わる C 文字列で、呼び出しの間生きている。カレントのフォルダーからの相対（AT_FDCWD）
    let rc = unsafe {
        renameat2(
            AT_FDCWD,
            from.as_ptr(),
            AT_FDCWD,
            to.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
#[cfg(windows)]
#[doc(hidden)]
pub fn move_without_replacing(from: &Path, to: &Path) -> io::Result<Moved> {
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    const ERROR_FILE_EXISTS: i32 = 80;
    const ERROR_ALREADY_EXISTS: i32 = 183;
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: どちらも NUL で終わる UTF-16 で、呼び出しの間生きている。フラグ 0 は MOVEFILE_REPLACE_EXISTING なし
    // （移動先があれば ERROR_ALREADY_EXISTS で断る）
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        return Ok(Moved::Done);
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => Ok(Moved::Occupied),
        _ => Err(e),
    }
}
/// NUL で終わる UTF-16 のパス。MAX_PATH に収まらない長さは、`std::fs` と同じく正規化した絶対パスを `\\?\` 形式にする。
#[cfg(windows)]
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    const MAX_PATH: usize = 260;
    let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let verbatim = |prefix: &str, rest: &[u16]| -> Vec<u16> {
        prefix.encode_utf16().chain(rest.iter().copied()).collect()
    };
    if units.len() + 1 >= MAX_PATH && !units.starts_with(&verbatim(r"\\?\", &[])) {
        let absolute: Vec<u16> = std::path::absolute(path)?
            .as_os_str()
            .encode_wide()
            .collect();
        units = if absolute.starts_with(&verbatim(r"\\?\", &[])) {
            absolute
        } else if absolute.starts_with(&verbatim(r"\\", &[])) {
            verbatim(r"\\?\UNC\", &absolute[2..])
        } else {
            verbatim(r"\\?\", &absolute)
        };
    }
    units.push(0);
    Ok(units)
}
fn absent(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e.into()),
    }
}
/// 開いたあとの保存先がまだあるか（消されていたら外部の変更として断る。中身は見ない）。
fn present(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Error::SaveConflict(
            "保存先が外部で消されています。上書きしません".into(),
        )),
        Err(e) => Err(e.into()),
        Ok(_) => Ok(()),
    }
}
/// 開いたあとの保存先の印を数える。消されていたら外部の変更として断る（無いファイルの代わりに書き始めない）。
fn read_target(path: &Path) -> Result<FileStamp> {
    match read_stamp(path) {
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::SaveConflict(
            "保存先が外部で消されています。上書きしません".into(),
        )),
        other => other,
    }
}
/// ファイルの印（SHA-256・長さ・更新時刻）を、流して数える（ファイル全体をメモリに読まない）。
#[doc(hidden)]
pub fn read_stamp(path: &Path) -> Result<FileStamp> {
    let metadata = fs::symlink_metadata(path)?;
    check(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "通常のファイルではありません",
    )?;
    let (sha256, length) = file_digest(path)?;
    let after = fs::metadata(path)?;
    conflict(
        length == metadata.len()
            && after.len() == metadata.len()
            && after.modified()? == metadata.modified()?,
        "読み込み中にファイルが変更されました",
    )?;
    Ok(FileStamp {
        sha256,
        length,
        modified: metadata.modified()?,
    })
}
/// 保存の一時ファイル。名前は保存ごとに一意（pid と通し番号）なので、保存が確定したあとも落とすときに必ず消しにいく。
/// 置き換える移動で無くなっていれば `NotFound` で無害、リンクで移して元の名前を消せなかったときの残りはここで片付く。
struct Pending {
    path: PathBuf,
    file: Option<File>,
}
impl Pending {
    fn create(path: PathBuf) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        let file = hide(&mut options).open(&path)?;
        Ok(Self {
            path,
            file: Some(file),
        })
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}
/// 保存のロック。「ロックのファイルがあるか」ではなく、開いたハンドルが OS の排他ロックを持っているかで決める。
/// 保存の途中でクラッシュして残ったファイルは誰も持っていないので次の保存の邪魔にならず、終わると消える。
#[doc(hidden)]
pub struct SaveLock {
    path: PathBuf,
    file: Option<File>,
    /// OS の排他ロックを実際に持っている（ロックの使えないファイルシステムでは持たずに続けるので false）。
    exclusive: bool,
}
/// 取る間に他の保存がロックのファイルを消して作り直した場合にやり直す回数（超えたら衝突として断る）。
const LOCK_ATTEMPTS: usize = 8;
impl SaveLock {
    /// 本物の `try_lock` で取る（保存は `save_locking` が `acquire_with` を通る。ここは試験の入口）。
    #[doc(hidden)]
    pub fn acquire(path: PathBuf) -> Result<Self> {
        Self::acquire_with(path, File::try_lock, |_| {})
    }
    /// `try_lock` は排他ロックを取る操作（試験が、ロックの使えないファイルシステムを差し込む口）。`locked` は排他ロックを取った
    /// 直後（パスが同じファイルを指すかの確認の前）に試行の番号で呼ばれる。試験が競合を作る口。
    #[doc(hidden)]
    pub fn acquire_with(
        path: PathBuf,
        mut try_lock: impl FnMut(&File) -> std::result::Result<(), TryLockError>,
        mut locked: impl FnMut(usize),
    ) -> Result<Self> {
        for attempt in 0..LOCK_ATTEMPTS {
            if let Ok(m) = fs::symlink_metadata(&path) {
                conflict(
                    !m.file_type().is_symlink(),
                    "ロックのファイルがシンボリックリンクです",
                )?;
            }
            let mut options = OpenOptions::new();
            options.read(true).write(true).truncate(false);
            // Windows は先頭の '.' で隠れないので、隠し属性を付けて作る
            hide(&mut options);
            // Windows は DELETE を共有しない: 開いている間は他から消せない（消すのは手放してから）
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0x1 | 0x2);
            let file = match options.create(true).open(&path) {
                Ok(file) => file,
                // Windows: 別の保存が手放して消す途中のファイルは、消し終わるまで開けず共有違反になる。持っているのは別の保存
                // （本当のアクセス拒否・場所の不具合とは違うので、ここだけを「進行中」にする）
                #[cfg(windows)]
                Err(e) if e.raw_os_error() == Some(32) => return Err(in_progress()),
                // Windows: 消している途中（削除の保留）のファイルを開くと ERROR_ACCESS_DENIED（5）になる。消し終わるまでの
                // 短い間だけなので、少し待ってやり直す。何度でも拒否されるなら本当のアクセス拒否として返す
                #[cfg(windows)]
                Err(e) if e.raw_os_error() == Some(5) && attempt + 1 < LOCK_ATTEMPTS => {
                    std::thread::sleep(std::time::Duration::from_millis(1 << attempt.min(4)));
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let exclusive = match try_lock(&file) {
                Ok(()) => true,
                // 持っているのは別の保存。そのファイルは消さずに断る
                Err(TryLockError::WouldBlock) => return Err(in_progress()),
                // ロックの使えない場所（ロックを取る操作そのものが失敗する FUSE・一部のネットワークのファイルシステム）。
                // C#（.NET の FileShare.None）と同じく排他なしで続ける。断ると、その場所へは二度と保存できない。
                // 置換の前の印の確かめは残る
                Err(TryLockError::Error(_)) => false,
            };
            locked(attempt);
            // 取る間に消されて作り直されていたら、いま持っているのは誰も見ないファイル。手放してやり直す
            if names_the_same_file(&file, &path) {
                return Ok(Self {
                    path,
                    file: Some(file),
                    exclusive,
                });
            }
        }
        Err(in_progress())
    }
}
impl Drop for SaveLock {
    fn drop(&mut self) {
        let Some(file) = self.file.take() else {
            return;
        };
        // Unix はロックを持ったまま消してから手放す（消す前に取った他の保存は、手放した後の同一性の確認でやり直す）。
        // 取ってから別のファイルに替わっていたら、他の保存のロックなので消さない
        #[cfg(unix)]
        {
            if names_the_same_file(&file, &self.path) {
                let _ = fs::remove_file(&self.path);
            }
            drop(file);
        }
        // Windows は手放してから消す。その間に他が開いていれば消えずに失敗するので、そのまま残す
        #[cfg(not(unix))]
        {
            drop(file);
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn in_progress() -> Error {
    Error::SaveConflict("別の保存が進行中です".into())
}
/// 開いたハンドルとパスが同じファイルか。パスのシンボリックリンクは辿らない（辿らないので別のファイルとして断る）。
/// Unix 以外は、持っている間は他から消せない（共有しない）ので常に同じ。
#[cfg(unix)]
fn names_the_same_file(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::symlink_metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}
#[cfg(not(unix))]
fn names_the_same_file(_: &File, _: &Path) -> bool {
    true
}
