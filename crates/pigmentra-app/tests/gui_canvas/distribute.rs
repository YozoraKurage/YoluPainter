//! 配布用に保存: 開いているものを変えずに、作った人が気づかないまま残る物（PSD の原本・使っていないアセット・出どころのパス・モデルの参照・
//! メッシュマップ・古い状態・知らないエントリ）を除いた写しを書く。ウィンドウ・切り替え・保存先・置き換え・断る理由・日英・ウィンドウの画像。
//! 取り込み直した PSD の古い原本が、いつもの保存に残らないことも確かめる。`headless_` で始まる試験は画面を描かない。
//! Unity 版が作った .pgt（PSD の原本・file と unityAsset の出どころ・thumbnail・brush.json・view.json）は試験の中で組み立てる。
use crate::common::drive::Drive;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pigmentra_app::bake::BakeBackend;
use pigmentra_app::lang::Lang;
use pigmentra_app::psd::{PsdAction, PsdTarget};
use pigmentra_app::recovery::{DiskSpace, RecoveryAction, RecoverySettings, SpaceProbe};
use pigmentra_app::state::{Action, AppState};
use pigmentra_core::Rgba8;
use pigmentra_io::{
    shelf::Shelf, Archive, GenerationStore, NativeDocument, Project, WriterInfo, INFO_NAME,
};

/// 試験ごとの一時フォルダ（終わったら消す）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "pigmentra-app-distribute-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SENTINELS: [&str; 5] = [
    "C:\\Users\\tester\\textures\\scratch.png",
    "Assets/Textures/Rust.png",
    "C:\\Users\\tester\\models\\Prop.fbx",
    "0123456789abcdef0123456789abcdef",
    "Prop.fbx",
];

fn writer() -> WriterInfo {
    WriterInfo {
        app: "Pigmentra".into(),
        version: "0.2.0".into(),
        unity: "2022.3.22f1".into(),
    }
}

fn rid(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-{n:012x}")
}

fn pixels(seed: u32) -> Vec<u8> {
    (0..16u32).map(|i| (seed * 37 + i * 11) as u8 | 1).collect()
}

fn entries_of(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    Project::read(bytes)
        .unwrap()
        .original_archive()
        .entries()
        .iter()
        .map(|(n, b)| (n.clone(), b.bytes().unwrap().to_vec()))
        .collect()
}

fn read_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    entries_of(&std::fs::read(path).unwrap())
}

/// Unity 版が作ったような .pgt をディスクに作る: 1 つのセット（描いた画素 1 つ）に、PSD の原本・メッシュマップ・サムネイル・ブラシの設定・
/// モデルの参照のある view.json・知らないエントリ、使っていない棚の画像 2 つ（file と unityAsset の出どころ）。返すのはセットの ID。
fn unity_style(path: &Path) -> String {
    let mut s = AppState::new(64, 64);
    let layer = s.selected_layer().unwrap();
    s.doc_mut()
        .set_pixel(layer, 3, 4, Rgba8::new(200, 10, 20, 255))
        .unwrap();
    let uid = s.sets().current().uid;
    s.rename_set(uid, "Body").unwrap();
    s.act(Action::SaveProjectAs(path.to_path_buf()));
    assert!(s.message().starts_with("保存しました"), "{}", s.message());
    let project = Project::read(&std::fs::read(path).unwrap()).unwrap();
    let id = project.sets()[0].id.clone();
    let mut shelf = Shelf::new(1 << 30);
    shelf
        .add_image(
            &rid(1),
            "Scratch",
            &pixels(1),
            2,
            2,
            "srgb",
            serde_json::json!({"type":"file","path":SENTINELS[0],"sha256":"a".repeat(64),"length":10}),
        )
        .unwrap();
    shelf
        .add_image(
            &rid(2),
            "Rust",
            &pixels(2),
            2,
            2,
            "srgb",
            serde_json::json!({"type":"unityAsset","guid":SENTINELS[3],"path":SENTINELS[1],"stamp":"s","readThroughGpu":false}),
        )
        .unwrap();
    let project = project.with_shelf(&shelf, writer()).unwrap();
    let mut files: BTreeMap<String, Vec<u8>> = project
        .original_archive()
        .entries()
        .iter()
        .map(|(n, b)| (n.clone(), b.bytes().unwrap().to_vec()))
        .collect();
    files.insert(
        format!("sets/{id}/imported-original.psd"),
        b"8BPS-fake-original".to_vec(),
    );
    files.insert(format!("sets/{id}/meshmap-Id.bin"), b"mesh".to_vec());
    files.insert("extra.dat".into(), b"unknown".to_vec());
    files.insert("thumbnail.png".into(), b"old-thumbnail".to_vec());
    files.insert("brush.json".into(), b"{\"schema\":3}".to_vec());
    let view = serde_json::json!({
        "modelAssetGuid": SENTINELS[3],
        "selectedChannel": 0,
        "standaloneModel": { "path": "models/Prop.fbx" },
    });
    files.insert(
        "view.json".into(),
        serde_json::to_vec_pretty(&view).unwrap(),
    );
    std::fs::write(
        path,
        Archive::from_entries(files).unwrap().to_bytes().unwrap(),
    )
    .unwrap();
    id
}

fn paint_psd(path: &Path) {
    let mut s = AppState::new(32, 32);
    s.bake_mut().backend = pigmentra_app::bake::BakeBackend::Cpu;
    let layer = s.selected_layer().unwrap();
    for y in 0..32 {
        for x in 0..16 {
            s.doc_mut()
                .set_pixel(layer, x, y, Rgba8::new(255, 0, 0, 255))
                .unwrap();
        }
    }
    s.act(Action::Psd(PsdAction::Export(path.to_path_buf())));
    s.wait_psd();
    assert!(path.exists(), "{}", s.message());
}

// ───────── いつもの保存: 取り込み直した PSD の古い原本 ─────────

// ───────── 配布用の写し ─────────

// ───────── いつもの保存と同じ組み立て（状態ごと）・ウィンドウなしの流れの断り・復旧 ─────────

fn plenty() -> SpaceProbe {
    const GIB: u64 = 1 << 30;
    Arc::new(|_| {
        Some(DiskSpace {
            total: 1000 * GIB,
            available: 900 * GIB,
        })
    })
}

fn recovery_session(root: &Path) -> AppState {
    let mut s = AppState::new_in(32, 32, Lang::Ja);
    s.bake_mut().backend = BakeBackend::Cpu;
    s.recovery_mut().set_space_probe(Some(plenty()));
    s.recovery_enable(
        root.to_path_buf(),
        RecoverySettings {
            interval_seconds: 15,
            strokes_between: 0,
            generations_to_keep: 3,
            directory: None,
            ..RecoverySettings::default()
        },
    )
    .unwrap();
    s
}

#[test]
fn headless_a_checkpoint_after_a_psd_reimport_has_no_stale_original_and_neither_has_the_save_after_recovery(
) {
    let dir = TempDir::new("recovered");
    let root = dir.path("recovery");
    let path = dir.path("Work.pgt");
    let id = unity_style(&path);
    let original = format!("sets/{id}/imported-original.psd");
    let mut s = recovery_session(&root);
    s.act(Action::OpenProject(path.clone()));
    assert!(read_entries(&path).contains_key(&original));
    // 今のセットの文書を別の PSD に替える
    let psd = dir.path("Other.psd");
    paint_psd(&psd);
    let old_doc = s.doc().id();
    s.act(Action::Psd(PsdAction::Import {
        path: psd,
        target: PsdTarget::CurrentSet,
    }));
    s.wait_psd();
    if s.psd().import_check.is_some() {
        s.act(Action::Psd(PsdAction::ConfirmImport));
    }
    assert_ne!(s.doc().id(), old_doc, "文書が替わった: {}", s.message());
    // 書き置き: 古い原本を持ち越さない（開き直したときの次の保存の元になるため）
    let t0 = Instant::now();
    s.recovery_tick_at(t0);
    s.recovery_tick_at(t0 + Duration::from_secs(16));
    s.recovery_wait();
    assert_eq!(s.recovery().checkpoints(), 1, "{}", s.message());
    let store = GenerationStore::new(s.recovery().session_dir().unwrap());
    let mut files = store.load().unwrap().files;
    files.remove(INFO_NAME);
    let checkpoint = Project::from_entries(files).unwrap();
    assert!(
        !checkpoint
            .original_archive()
            .entries()
            .contains_key(&original),
        "書き置きに古い原本が残っている"
    );
    assert_eq!(
        checkpoint.sets()[0].document.to_bytes().unwrap(),
        NativeDocument::from_core(s.doc()).unwrap().to_bytes()
    );
    // 落ちて、復旧で開いて保存しても、古い原本は戻らない
    assert!(s.recovery().is_idle());
    drop(s);
    let mut s2 = recovery_session(&root);
    s2.recovery_apply(RecoveryAction::Open);
    assert!(s2.message().starts_with("復旧しました"), "{}", s2.message());
    let saved = dir.path("Recovered.pgt");
    s2.act(Action::SaveProjectAs(saved.clone()));
    assert!(s2.message().starts_with("保存しました"), "{}", s2.message());
    let entries = read_entries(&saved);
    assert!(
        !entries.contains_key(&original),
        "復旧のあとの保存に古い原本が戻った: {:?}",
        entries.keys()
    );
    // 元の作業用のファイルには手を付けていない（古い原本はそこに残る）
    assert!(read_entries(&path).contains_key(&original));
}

// ───────── ウィンドウ（画面） ─────────

// ───────── アセットを 1 つずつ含める・外す ─────────
