//! Live Link で受けたマテリアルの値（Unity の本物の lilToon のマテリアル）を、テクスチャセットの「受けた見た目」にする。
//!
//! 利用者の設定と、Unity から来た値のどちらで描くかの決まり:
//! - Unity から来た値は、そのマテリアルのテクスチャセットの文書の「受けた見た目」（`Document::set_received_look`）として持つ。Undo にも
//!   版にも入らない（受け取りは利用者の操作ではなく、Undo で戻すと Unity の本物と食い違う）。
//! - 描く見た目は、受けた値の上に利用者の設定を重ねたもの（`MaterialLook::over`）。欄で変えた項目（利用者の設定にある項目）だけが勝ち、
//!   ほかは Unity の値で描く。描き方（標準・lilToon）は、欄で選んでいなければ Unity の値（lilToon）。
//! - lilToon でないマテリアル（[`is_liltoon`]。名前だけでは決めない）は、受けた見た目を外す（値は描かない）。
//! - 描いていないスロットの絵は、頼みの絵のファイルから読んで受けた見た目の中に持ち（保存しない。開き直すとファイルから読み直す）、
//!   全部のマテリアルの合計を [`MAX_RECEIVED_IMAGE_BYTES`] までにする。スタンドアロンが描く絵で見せるスロット（[`SHOWN`]。Color の
//!   `_MainTex`）は、絵ではなくそのチャンネルで描く。

use std::collections::BTreeMap;
use std::sync::Arc;

use pigmentra_core::look::{
    LookKind, LookValue, MaterialLook, MissingImage, ReceivedImage, ReceivedLook, TextureSource,
    MAX_KEYWORDS, MAX_NAME, MAX_PROPERTIES, MAX_SHADER_NAME, MAX_TEXTURES,
};
use pigmentra_core::Channel;
use pigmentra_protocol::files::Material;

/// 受けた絵の画素のバイトの合計の上限（全部のマテリアル。超える絵は持たず、スロットは「予算を超える」）。
pub const MAX_RECEIVED_IMAGE_BYTES: u64 = 256 << 20;

/// 受けた絵の辺の上限（大きな絵は縮めて持つ）。
pub const MAX_RECEIVED_SIDE: u32 = 2048;

/// スタンドアロンが描く絵で見せるスロット（チャンネルとプロパティ）。ほかのスロットは Unity の絵（ファイル）で見せる。
pub const SHOWN: &[(Channel, &str)] = &[(Channel::Color, "_MainTex")];

/// lilToon のマテリアルが持つ版の値（lilToon のシェーダーが宣言する隠しのプロパティ）。
pub const LILTOON_VERSION_PROPERTY: &str = "_lilToonVersion";

/// lilToon の UPM パッケージの名前。
pub const LILTOON_PACKAGE: &str = "jp.lilxyzw.liltoon";

/// lilToon のマテリアルか。シェーダーの名前だけでは決めない（似た名前のシェーダーを lilToon として描かない）: 値に
/// [`LILTOON_VERSION_PROPERTY`] がある（lilToon のシェーダーが宣言する）か、シェーダーが lilToon のパッケージ（[`LILTOON_PACKAGE`]）の物のとき。
pub fn is_liltoon(material: &Material) -> bool {
    let v = &material.values;
    v.floats.contains_key(LILTOON_VERSION_PROPERTY)
        || v.ints.contains_key(LILTOON_VERSION_PROPERTY)
        || material.shader.package == LILTOON_PACKAGE
}

/// 名前が見た目の設定に入る形か（UTF-16 で 1〜`max` 文字、制御文字なし）。
fn name_fits(s: &str, max: usize) -> bool {
    let n = s.encode_utf16().count();
    n >= 1 && n <= max && !s.chars().any(char::is_control)
}

/// 人に見せる文を見た目の設定に入る形にする（制御文字を除き、`max` 文字まで）。
fn clean_text(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars().filter(|c| !c.is_control()) {
        if out.encode_utf16().count() + c.len_utf16() > max {
            break;
        }
        out.push(c);
    }
    out
}

/// 受けたマテリアルから、受けた見た目を作る。`images` は絵のファイルから読んだスロットの絵、`missing` は絵の無いスロットの理由。
/// lilToon でなければ None（受けた見た目を外す）。見た目の設定に入らない名前（長すぎる・制御文字）は落とす。テクスチャの拡大と
/// ずらし（`scale`・`offset`）は、値に `<スロット>_ST` が無いときだけ値にする。
pub fn received_look(
    material: &Material,
    images: &BTreeMap<String, Arc<ReceivedImage>>,
    missing: &BTreeMap<String, MissingImage>,
) -> Option<ReceivedLook> {
    let shader = &material.shader;
    if !is_liltoon(material) {
        return None;
    }
    let fits = |s: &str| name_fits(s, MAX_NAME);
    let mut look = MaterialLook {
        kind: LookKind::LilToon,
        shader: if name_fits(&shader.name, MAX_SHADER_NAME) {
            shader.name.clone()
        } else {
            String::new()
        },
        shader_guid: if fits(&shader.guid) {
            shader.guid.clone()
        } else {
            String::new()
        },
        shader_version: if fits(&shader.version) {
            shader.version.clone()
        } else {
            String::new()
        },
        render_queue: shader.render_queue,
        ..MaterialLook::default()
    };
    let v = &material.values;
    let entries = v
        .floats
        .iter()
        .map(|(k, x)| (k, LookValue::Float(*x)))
        .chain(v.ints.iter().map(|(k, x)| (k, LookValue::Int(*x))))
        .chain(v.colors.iter().map(|(k, x)| (k, LookValue::Color(*x))))
        .chain(v.vectors.iter().map(|(k, x)| (k, LookValue::Vector(*x))));
    for (name, value) in entries {
        if look.properties.len() < MAX_PROPERTIES && fits(name) && value.is_finite() {
            look.properties.insert(name.clone(), value);
        }
    }
    for t in &material.textures {
        let st = format!("{}_ST", t.property);
        if look.properties.len() < MAX_PROPERTIES && fits(&st) && !look.properties.contains_key(&st)
        {
            let value = LookValue::Vector([t.scale[0], t.scale[1], t.offset[0], t.offset[1]]);
            if value.is_finite() {
                look.properties.insert(st, value);
            }
        }
    }
    for k in &shader.keywords {
        if look.keywords.len() < MAX_KEYWORDS
            && fits(k)
            && !k.contains(' ')
            && !look.keywords.contains(k)
        {
            look.keywords.push(k.clone());
        }
    }
    for (channel, property) in SHOWN {
        look.textures
            .insert((*property).to_owned(), TextureSource::Channel(*channel));
    }
    let source = clean_text(
        format!("{} {}", shader.name, shader.version).trim(),
        MAX_SHADER_NAME,
    );
    let mut out = ReceivedLook {
        look,
        source,
        ..ReceivedLook::default()
    };
    for t in &material.textures {
        let slot = &t.property;
        if out.look.textures.contains_key(slot)
            || !fits(slot)
            || out.images.len() + out.missing.len() >= MAX_TEXTURES
        {
            continue;
        }
        if let Some(image) = images.get(slot) {
            out.images.insert(slot.clone(), image.clone());
        } else if let Some(why) = missing.get(slot) {
            out.missing.insert(slot.clone(), *why);
        }
    }
    Some(out)
}

