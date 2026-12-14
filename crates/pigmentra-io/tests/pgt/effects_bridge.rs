//! 効果（フィルターのスタック・Generator・Anchor・塗りつぶしの画像と投影・グラデーション）の正本と core の行き来。
//! 正解は C# の実際の書き手が作った正本と、同じ文書のレイヤーごとの評価した出力・入力。
//! 全チャンネルの合成（`*.composite`）は、合成の式が f32 の core の式になってから core で撮り直した（`PIGMENTRA_GOLDEN_UPDATE=1`）。
use pigmentra_core::generator::{MapKind, MapState};
use pigmentra_core::{
    Channel, Document, EffectInputs, ImageId, ImageInput, MapInput, ModelFrame, Rect,
};
use pigmentra_io::NativeDocument;

pub const FIXTURES: [&str; 5] = [
    "effects-filters",
    "effects-generators",
    "effects-anchors",
    "effects-fills",
    "effects-paths",
];

pub fn read(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

struct Cursor<'a>(&'a [u8], usize);
impl Cursor<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let s = &self.0[self.1..self.1 + n];
        self.1 += n;
        s
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn f64(&mut self) -> f64 {
        f64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
}

/// C# の Guid のバイト列から、正本の ID と同じ u128（core_bridge と同じ並べ替え）。
pub fn image_id(mut guid: [u8; 16]) -> ImageId {
    guid[..4].reverse();
    guid[4..6].reverse();
    guid[6..8].reverse();
    ImageId(u128::from_be_bytes(guid))
}

/// `EffectFixture.WriteInputs` が書いた入力の写し。
pub fn inputs() -> EffectInputs {
    inputs_with_images().0
}

/// 入力と、その画像の (ID, 幅, 高さ)。
pub fn inputs_with_images() -> (EffectInputs, Vec<(ImageId, u32, u32)>) {
    let bytes = read("effects-inputs.bin");
    let mut c = Cursor(&bytes, 0);
    let mut inputs = EffectInputs::new();
    let mut images = Vec::new();
    for _ in 0..c.i32() {
        let kind = [
            MapKind::WorldNormal,
            MapKind::Position,
            MapKind::AmbientOcclusion,
            MapKind::Curvature,
            MapKind::Thickness,
            MapKind::TangentNormal,
            MapKind::Height,
            MapKind::Id,
            MapKind::BentNormal,
            MapKind::Opacity,
        ][c.i32() as usize];
        let (w, h) = (c.i32() as u32, c.i32() as u32);
        let key = String::from_utf8(c.take(64).to_vec()).unwrap();
        let min = [c.f64(), c.f64(), c.f64()];
        let max = [c.f64(), c.f64(), c.f64()];
        assert_eq!(c.u8(), 0);
        let n = (w * h) as usize * kind.channels();
        let data: Vec<u16> = (0..n)
            .map(|_| u16::from_le_bytes(c.take(2).try_into().unwrap()))
            .collect();
        let coverage = c.take((w * h) as usize).to_vec();
        inputs = inputs
            .with_map(
                MapInput::new(
                    kind,
                    w,
                    h,
                    data,
                    coverage,
                    min,
                    max,
                    &key,
                    MapState::Current,
                )
                .unwrap(),
            )
            .unwrap();
    }
    let frame = [
        c.f64(),
        c.f64(),
        c.f64(),
        c.f64(),
        c.f64(),
        c.f64(),
        c.f64(),
    ];
    inputs = inputs.with_frame(Some(
        ModelFrame::new(
            [frame[0], frame[1], frame[2]],
            [frame[3], frame[4], frame[5], frame[6]],
        )
        .unwrap(),
    ));
    for _ in 0..c.i32() {
        let id: [u8; 16] = c.take(16).try_into().unwrap();
        let (w, h) = (c.i32() as u32, c.i32() as u32);
        let space = match c.u8() {
            0 => pigmentra_core::ImageColorSpace::Unspecified,
            1 => pigmentra_core::ImageColorSpace::Srgb,
            _ => pigmentra_core::ImageColorSpace::Linear,
        };
        let pixels = c.take((w * h * 4) as usize).to_vec();
        images.push((image_id(id), w, h));
        inputs = inputs.with_image(image_id(id), ImageInput::new(w, h, pixels, space).unwrap());
    }
    assert_eq!(c.1, bytes.len());
    (inputs, images)
}

/// C# の `EffectFixture.Save` と同じ並び: 全チャンネル（番号の順）の合成、続けて Normal のファイル出力。
pub fn composites(doc: &Document) -> Vec<u8> {
    let rect = Rect::new(0, 0, doc.width(), doc.height());
    let mut out = Vec::new();
    for c in Channel::ALL {
        out.extend(doc.composite_channel(c, rect).unwrap());
    }
    out.extend(doc.normal_file_output(u64::MAX).unwrap());
    out
}

/// C# の評価と比べるため、塗りつぶしの画像をどれも異方性のフィルターなしで読ませる（C# の `FillImageSampler` は等方の三線形だけ。
/// このアプリの既定の異方性の読みは、core の `fill_image` の試験が確かめる）。
pub fn isotropic(core: &mut Document) {
    let layers: Vec<(pigmentra_core::LayerId, Vec<pigmentra_core::Channel>)> = core
        .layers()
        .iter()
        .map(|l| (l.id(), l.fill_images().map(|(c, _)| c).collect()))
        .filter(|(_, c): &(_, Vec<_>)| !c.is_empty())
        .collect();
    for (id, channels) in layers {
        core.set_fill_isotropic_for_load(id, &channels).unwrap();
    }
}

pub fn open(name: &str) -> (NativeDocument, Document) {
    let native = NativeDocument::read(&read(&format!("{name}.utpaint"))).unwrap();
    assert_eq!(native.version(), 21, "{name}");
    assert!(
        native.core_issues().is_empty(),
        "{name}: {:?}",
        native.core_issues()
    );
    let mut core = native.to_core().unwrap();
    core.set_effect_inputs(inputs()).unwrap();
    (native, core)
}

/// ブロックの大きさは結果を変えない（正解と全バイト一致のまま、評価のブロックを替える）。
#[test]
fn block_size_does_not_change_the_pixels() {
    for name in FIXTURES {
        for block in [8, 16, 24, 40, 100, 256, 4096] {
            let (_, mut core) = open(name);
            isotropic(&mut core);
            core.set_filter_block_pixels(block).unwrap();
            assert!(
                composites(&core) == read(&format!("{name}.composite")),
                "{name} ブロック {block}"
            );
        }
    }
}

// ───────── Rust の編集 API で作った文書 ─────────
