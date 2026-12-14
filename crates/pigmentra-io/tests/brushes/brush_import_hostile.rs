//! 信頼できないブラシファイル: 壊し方の網羅（全バイトの書き換え・全長での切り詰め・極端な値・ゴミ）と、大きさ・数・深さの上限。
//! どの入力でもパニックせず、断るか、検証を通るブラシを返す（`Core` の断りは読み手の不具合なので出てはいけない）。

use crate::brush_files;

use brush_files::*;
use pigmentra_io::brushes::{import_bytes, BrushImportError, FileKind};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

static IMPORTED: AtomicUsize = AtomicUsize::new(0);
static REFUSED: AtomicUsize = AtomicUsize::new(0);

/// 画面に出る文に、ファイルから来た制御文字（改行など）が残らない。
fn no_control(text: &str, what: &str) {
    assert!(
        !text.chars().any(|c| c.is_control()),
        "{what}: 文に制御文字: {text:?}"
    );
}

/// 1 つの入力の結果が満たすべきこと。壊れた形でも、決まった型で断るか、使えるブラシを返す。
fn check(kind: FileKind, bytes: &[u8], what: &str) {
    let result = catch_unwind(AssertUnwindSafe(|| import_bytes(kind, bytes, Some("F"))));
    let result = match result {
        Ok(r) => r,
        Err(_) => panic!("パニックした: {what}"),
    };
    match result {
        Ok(set) => {
            IMPORTED.fetch_add(1, Ordering::Relaxed);
            for b in &set.brushes {
                assert!(b.brush.validate().is_ok(), "検証を通らないブラシ: {what}");
                assert!(
                    !b.name.is_empty() && !b.name.chars().any(|c| c.is_control()),
                    "{what}: {:?}",
                    b.name
                );
                for t in b.brush.tip.image.iter().chain(b.brush.tip.images.iter()) {
                    assert!(t.width() <= 2048 && t.height() <= 2048);
                }
                for n in &b.unrepresented {
                    assert!(!n.to_string().is_empty() && !n.english().is_empty());
                    no_control(&n.to_string(), what);
                    no_control(&n.english(), what);
                }
            }
            for n in &set.notes {
                assert!(!n.to_string().is_empty() && !n.english().is_empty());
                no_control(&n.to_string(), what);
                no_control(&n.english(), what);
            }
        }
        Err(BrushImportError::Core(e)) => panic!("読み手が範囲外の設定を作った（{e}）: {what}"),
        Err(e) => {
            REFUSED.fetch_add(1, Ordering::Relaxed);
            assert!(!e.to_string().is_empty() && !e.english().is_empty());
            no_control(&e.to_string(), what);
            no_control(&e.english(), what);
        }
    }
}

/// 壊し方の試験の土台にする、小さな .sut（ページ 512 バイト）。筆先・質感・影響元・表せない設定を一通り持つ。
fn sut_base() -> Vec<u8> {
    use brush_files::sut::*;
    let tip = png_gray(2, 2, &[0, 255, 255, 0]);
    let grain = png_gray(2, 1, &[255, 40]);
    let mut builder = SutBuilder::new()
        .node("Tool", 0, 0)
        .material(Some("tip_a"), tar(&[("thumbnail/thumbnail.png", &tip)]))
        .material(Some("grain"), tar(&[("thumbnail/thumbnail.png", &grain)]))
        .brush(
            "Painter",
            1,
            &[
                ("BrushSize", real(30.0)),
                ("Opacity", int(90)),
                ("BrushFlow", int(70)),
                ("BrushInterval", int(20)),
                ("BrushThickness", int(80)),
                ("BrushUsePatternImage", int(1)),
                (
                    "BrushPatternImageArray",
                    blob(refs(&[["x/tip_a.png", "cat/a", "tip_a"]])),
                ),
                (
                    "TextureImage",
                    blob(refs(&[["x/grain.png", "cat/g", "grain"]])),
                ),
                ("TextureDensity", int(60)),
                (
                    "BrushSizeEffector",
                    blob(effector(
                        44,
                        0x10 | 0x40,
                        20,
                        &[&[(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)]],
                    )),
                ),
                ("OpacityEffector", blob(effector(40, 0x10, 0, &[]))),
                ("BrushUseSpray", int(1)),
                ("BrushMixColor", int(25)),
            ],
        );
    builder.filler = 12;
    builder.page_size = 512;
    builder.build()
}

/// 決まった乱数（xorshift）。
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn random_garbage_and_random_corruptions_never_panic() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let (v1, v2) = abr_v1v2();
    let bases: Vec<(FileKind, Vec<u8>)> = vec![
        (FileKind::Abr, v1),
        (FileKind::Abr, v2),
        (FileKind::Abr, abr_v10()),
        (FileKind::Abr, dual_file(120.0)),
        (FileKind::Pat, pat_file()),
        (
            FileKind::Gbr,
            gbr_gray(3, 2, &[1, 2, 3, 4, 5, 6], "Tip", 50),
        ),
        (FileKind::Gih, gih("Hose\n3 ncells:3\n", &cells())),
        (FileKind::Sut, sut_base()),
    ];
    for round in 0..3000 {
        // 完全なゴミ
        let len = (rng.next() % 300) as usize;
        let garbage: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        for kind in [
            FileKind::Abr,
            FileKind::Pat,
            FileKind::Gbr,
            FileKind::Gih,
            FileKind::Vbr,
            FileKind::Png,
            FileKind::Sut,
        ] {
            check(kind, &garbage, &format!("ゴミ {round}"));
        }
        // 正しい形を数か所壊したもの
        let (kind, base) = &bases[round % bases.len()];
        let mut m = base.clone();
        for _ in 0..1 + rng.next() % 6 {
            let i = (rng.next() as usize) % m.len();
            m[i] = rng.next() as u8;
        }
        check(*kind, &m, &format!("乱れ {round}"));
    }
}

// ---------------- 大きさ・数・深さの上限 ----------------
