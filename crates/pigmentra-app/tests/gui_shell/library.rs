//! 個人のライブラリ（設定の「棚の場所」のフォルダ）とアセットの欄の試験。`headless_` で始まる試験は画面を描かず、Wine でも回る。
//! 一覧・項目を見る（別のスレッド）・サムネイルのキャッシュ・プロジェクトで使う・ライブラリへ入れる・足す・消す・置く。
//! 素材はこのリポジトリの人工データ（pigmentra-io の tests/fixtures/smart）と、試験の中で作ったものだけを使う。
use crate::common;
use crate::common::drive::Drive;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use pigmentra_app::library::Source;
use pigmentra_app::state::{Action, AppState};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../pigmentra-io/tests/fixtures/smart")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

/// 試験ごとの使い捨てのフォルダ（終わると消す）。
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let path = std::env::temp_dir().join(format!(
            "pigmentra-libapp-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Dir(path)
    }

    /// ライブラリのフォルダ（この中に作る）。
    fn library(&self) -> PathBuf {
        self.0.join("library")
    }

    fn put(&self, rel: &str, bytes: &[u8]) {
        let path = self.library().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// ライブラリの中のファイル（一時ファイルを除く）の相対パス。
    fn files(&self) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            let Ok(read) = std::fs::read_dir(dir) else {
                return;
            };
            let mut items: Vec<_> = read.filter_map(|e| e.ok()).collect();
            items.sort_by_key(|e| e.file_name());
            for e in items {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else {
                    out.push(
                        path.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.library(), &self.library(), &mut out);
        out
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba(f(x, y)));
        }
    }
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

/// 3×2 の画像（透明な画素にも色を持たせる）。
fn sample_png() -> Vec<u8> {
    png(3, 2, |x, y| {
        [
            x as u8 * 80 + 1,
            y as u8 * 100 + 2,
            3,
            if (x + y) % 2 == 0 { 0 } else { 255 },
        ]
    })
}

// ───────── 一覧と、項目を見る ─────────

// ───────── プロジェクトで使う ─────────

// ───────── ライブラリへ入れる ─────────

// ───────── ファイルを足す・消す ─────────

// ───────── 置く ─────────

// ───────── 断りの言葉 ─────────

// ───────── 棚（プロジェクト）のサムネイルも別のスレッドで ─────────

// ───────── マテリアル（塗りつぶしレイヤー） ─────────

// ───────── 画面（egui_kittest） ─────────

mod ui {
    use super::*;
    use common::*;
    use egui::pos2;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    use pigmentra_app::PigmentraApp;

    /// ウィンドウに落としたファイル（パスだけ持つ）。
    #[derive(Debug)]
    struct Dropped(PathBuf);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    /// 項目を見終わるまで待って描く（見えている項目を頼む→できるまで待つ→描く、を 3 回）。
    fn settle(h: &mut Harness<'_, PigmentraApp>) {
        for _ in 0..3 {
            h.run();
            h.shelf_mut().wait_inspections();
            h.library_mut().wait_probes();
        }
        h.run();
    }

    fn st<'a>(h: &'a Harness<'_, PigmentraApp>) -> &'a AppState {
        h.app()
    }

    /// 人工のライブラリ（スマートマテリアル 2・スマートマスク・画像・ブラシのファイル・読めないファイル）を見せているウィンドウ。
    fn window(dir: &Dir) -> Harness<'static, PigmentraApp> {
        dir.put("Smart/raster.pgsmart", &fixture("raster.pgsmart"));
        dir.put("Smart/multi.pgsmart", &fixture("multi.pgsmart"));
        dir.put("Smart/mask.pgsmart", &fixture("mask.pgsmart"));
        dir.put("Images/pic.png", &sample_png());
        dir.put("Brushes/brush.pgbrush", &fixture("brush.pgbrush"));
        dir.put("broken.pgsmart", b"not a smart file");
        let mut h = app(1280.0, 1400.0, 64);
        click_tab(&mut h, pigmentra_app::Tab::Assets);
        // タブを押した時刻から間を空ける（このあとのダブルクリックの 1 回目が、タブの押下との 2 回押しに数えられないように）
        for _ in 0..30 {
            h.step();
        }
        h.prefs_mut().settings.library_folder = Some(dir.library());
        h.shelf_mut().show_builtin = false;
        h.run();
        h.get_by_label("ライブラリ").click();
        settle(&mut h);
        // 押した時刻から間を空ける（このあとのダブルクリックの 1 回目が、この押下との 2 回押しに数えられないように）
        wait(&mut h);
        h
    }

    fn wait(h: &mut Harness<'_, PigmentraApp>) {
        for _ in 0..30 {
            h.step();
        }
    }

    /// ポインタを `at` に置いてから、ファイルをウィンドウに落とす（落とした時点のポインタの位置で、落とし先が決まる）。
    fn drop_at(h: &mut Harness<'_, PigmentraApp>, at: egui::Pos2, files: &[&Path]) {
        move_to(h, at);
        h.step();
        for f in files {
            h.input_mut()
                .dropped_files
                .push(Arc::new(Dropped(f.to_path_buf())));
        }
        h.run();
        // 格子の外へ落とした PNG はファイルの取り込みのウィンドウの行になる。モーダルなので、後の操作を妨げないよう閉じる
        h.act(Action::DropIn(pigmentra_app::dropin::DropOp::Cancel));
        h.run();
    }

    /// ウィンドウに落とす PNG と、PNG でないファイル。
    fn files_to_drop(dir: &Dir, png_name: &str) -> (PathBuf, PathBuf) {
        let outside = dir.0.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let png_path = outside.join(png_name);
        std::fs::write(
            &png_path,
            png(2, 2, |x, y| [x as u8 * 90, y as u8 * 90, 5, 255]),
        )
        .unwrap();
        let notes = outside.join("notes.txt");
        std::fs::write(&notes, b"x").unwrap();
        (png_path, notes)
    }

    #[test]
    fn a_png_dropped_outside_the_library_grid_is_not_written_to_the_library() {
        let dir = Dir::new("ui-drop-outside");
        let mut h = window(&dir);
        let grid = st(&h).ui().library_grid_rect.expect("格子を描いている");
        let before = dir.files();
        let (png_path, _) = files_to_drop(&dir, "tip.png");
        // ウィンドウのほかの場所（格子の外）へ落とした PNG は、筆先・ステンシルなどほかの落とし先のもの
        for at in [
            pos2(grid.right() + 40.0, grid.center().y),
            pos2(grid.center().x, grid.top() - 8.0),
            pos2(640.0, 500.0),
        ] {
            assert!(!grid.contains(at), "{at:?}");
            drop_at(&mut h, at, &[&png_path]);
            h.app_mut().library_wait();
            assert_eq!(dir.files(), before, "{at:?}");
        }
        // ブラシのタブを開いている間（ライブラリの置き場のまま）、ブラシの一覧の上へ落とした PNG は筆先の取り込みへ行き、
        // ライブラリには何も書かない
        // （アセットの組の前をチャンネルにして、ライブラリの格子を隠す）
        click_tab(&mut h, pigmentra_app::Tab::Channels);
        h.run();
        assert_eq!(st(&h).library().source, Source::Library);
        assert!(
            st(&h).ui().library_grid_rect.is_none(),
            "格子は描いていない"
        );
        h.app_mut().attach_brush_store(dir.0.join("brush-store"));
        h.run();
        let brushes = st(&h).brushes().lib.user_count();
        let list = st(&h)
            .ui()
            .brushes_list_rect
            .expect("ブラシの一覧を描いている");
        drop_at(&mut h, list.center(), &[&png_path]);
        let started = std::time::Instant::now();
        while st(&h).is_brush_importing() && started.elapsed().as_secs() < 60 {
            h.run();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        h.app_mut().library_wait();
        assert_eq!(dir.files(), before, "ライブラリには何も書かない");
        assert_eq!(
            st(&h).brushes().lib.user_count(),
            brushes + 1,
            "筆先として取り込まれる: {}",
            st(&h).message()
        );
        // 棚のタブへ戻って、前の位置（ブラシの一覧があった所）へ落としても、格子の外は書かない
        click_tab(&mut h, pigmentra_app::Tab::Assets);
        h.run();
        let grid = st(&h).ui().library_grid_rect.expect("格子を描いている");
        drop_at(
            &mut h,
            pos2(grid.left() + 4.0, grid.top() - 30.0),
            &[&png_path],
        );
        assert_eq!(dir.files(), before);
    }
}
