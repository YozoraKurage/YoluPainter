//! 書き出しの「lilToon の詰め方」: lilToon のテンプレートで書き出すとき、見た目の設定が lilToon のセットは、テクスチャのスロットに
//! 割り当てたチャンネルを、スロットごとの画像（`<名前>[_<セット名>]_<スロットの末尾>.png`）にして足す。値は 3D ビューの lilToon の
//! 再現が読む値と同じ:
//!
//! - ユーザーチャンネル: 何も描いていない所はチャンネルの既定に重ねた値（スカラーは値を RGB に・A は 1）。
//! - 標準のチャンネル: テンプレートの画像と同じ（Color は合成そのまま、Emission は値 × アルファの不透明、Normal は Normal の出力、
//!   Roughness・Metallic・Height は R × A）。
//! - 成分ごとの詰め合わせ: R・G・B・A をそれぞれの元から（0・1・チャンネルの成分）。リニアの画像。
//!
//! テンプレートの画像と同じものになるスロット（メインカラー = Color、ノーマルマップ = Normal、発光 = Emission）と、プロジェクトの画像を
//! 割り当てたスロット（マットキャップの絵）は書かない。どのレイヤーも使っていないチャンネルだけを読むスロットも書かない（テンプレートの
//! 画像と同じ決まり）。

use pigmentra_core::export::{uses, ExportError, ExportImage, ExportImageKind, ExportScalar};
use pigmentra_core::look::{LookKind, PlaneSource, TextureSource};
use pigmentra_core::{Channel, ChannelKind, ColorSpace, Document};

use super::liltoon::SLOTS;

/// テンプレートの画像と同じ入力か（書かない）。
fn covered_by_template(slot: &str, source: &TextureSource) -> bool {
    matches!(
        (slot, source),
        ("_MainTex", TextureSource::Channel(Channel::Color))
            | ("_BumpMap", TextureSource::Channel(Channel::Normal))
            | ("_EmissionMap", TextureSource::Channel(Channel::Emission))
    )
}

/// lilToon の詰め方で足す画像（スロットの名前と、書き出しの取り決め）。見た目の設定が lilToon でなければ空。
pub fn extra_images(doc: &Document) -> Vec<(&'static str, ExportImage)> {
    // 描く見た目（Unity から受けた値があればその上に利用者の設定）で決める: 3D ビューで見たとおりに詰める
    let look = doc.drawn_look();
    if look.kind != LookKind::LilToon {
        return Vec::new();
    }
    let mut out = Vec::new();
    for slot in SLOTS {
        let Some(source) = look.textures.get(slot.name) else {
            continue;
        };
        if covered_by_template(slot.name, source) || matches!(source, TextureSource::Image(_)) {
            continue;
        }
        let channels: Vec<Channel> = source
            .channels()
            .into_iter()
            .filter(|c| doc.channel_info(*c).is_some())
            .collect();
        if !channels.iter().any(|c| uses(doc, *c)) {
            continue;
        }
        let image = match source {
            TextureSource::Channel(c) => match doc.channel_info(*c) {
                Some(info) if info.kind == ChannelKind::Normal => {
                    ExportImage::of(slot.suffix, ExportImageKind::Normal)
                }
                Some(info)
                    if info.kind == ChannelKind::Color && info.color_space == ColorSpace::Srgb =>
                {
                    ExportImage::of(slot.suffix, ExportImageKind::BaseColor)
                }
                _ => linear(slot.suffix),
            },
            _ => linear(slot.suffix),
        };
        out.push((slot.name, image));
    }
    out
}

fn linear(suffix: &str) -> ExportImage {
    // 中身は `slot_image` が作る。取り決め（リニア・ノーマルマップでない）だけを持つ入れ物
    ExportImage::pack(
        suffix,
        ExportScalar::Zero,
        ExportScalar::Zero,
        ExportScalar::Zero,
        ExportScalar::One,
    )
}

/// チャンネルの、lilToon の再現が読む値（straight RGBA8、行は下から上、文書の大きさ）。
fn channel_values(
    doc: &Document,
    channel: Channel,
    max_working_bytes: u64,
) -> Result<Vec<u8>, ExportError> {
    let n = doc.width() as u64 * doc.height() as u64;
    if 4 * n > max_working_bytes {
        return Err(ExportError::WorkingBudgetExceeded {
            needed: 4 * n,
            allowed: max_working_bytes,
        });
    }
    let info = doc
        .channel_info(channel)
        .ok_or(ExportError::InvalidArgument("チャンネルが無い"))?
        .clone();
    if channel == Channel::Normal {
        return Ok(doc.normal_output(max_working_bytes)?);
    }
    let mut px = doc.composite_channel(channel, doc.bounds())?;
    if channel == Channel::Color {
        return Ok(px);
    }
    if channel.is_standard() {
        // Emission は値 × アルファの不透明、スカラーは R × A を RGB に
        for p in px.as_chunks_mut::<4>().0 {
            let a = p[3] as u32;
            let mul = |v: u8| ((v as u32 * a + 127) / 255) as u8;
            if channel == Channel::Emission {
                p[0] = mul(p[0]);
                p[1] = mul(p[1]);
                p[2] = mul(p[2]);
            } else {
                let v = mul(p[0]);
                p[0] = v;
                p[1] = v;
                p[2] = v;
            }
            p[3] = 255;
        }
        return Ok(px);
    }
    // ユーザーチャンネル: 乗算済みにして既定に重ねる（3D ビューの `fetch` と同じ式）
    let d = info.default.to_array();
    for p in px.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for k in 0..4 {
            let premult = if k == 3 {
                a
            } else {
                (p[k] as u32 * a + 127) / 255
            };
            let v = premult + (d[k] as u32 * (255 - a) + 127) / 255;
            p[k] = v.min(255) as u8;
        }
        if info.kind == ChannelKind::Scalar {
            p[1] = p[0];
            p[2] = p[0];
            p[3] = 255;
        }
    }
    Ok(px)
}

/// スロットの画像を作る（`extra_images` に出たスロット）。作業のバイト数（`max_working_bytes`）は、確保の前に同時に持つ量で
/// 見積もって断る: チャンネル 1 つなら合成の 1 枚（4n）、成分ごとの詰め合わせなら出力と、読むチャンネルの合成を 1 つずつ（8n。
/// チャンネルごとに合成して出力へ書いたら捨てる）。
pub fn slot_image(
    doc: &Document,
    slot: &str,
    max_working_bytes: u64,
) -> Result<Vec<u8>, ExportError> {
    let source = doc
        .drawn_look()
        .textures
        .get(slot)
        .copied()
        .ok_or(ExportError::InvalidArgument("割り当ての無いスロット"))?;
    match source {
        TextureSource::Channel(c) => channel_values(doc, c, max_working_bytes),
        TextureSource::Packed(planes) => {
            let n = doc.width() as u64 * doc.height() as u64;
            let reads = planes.iter().any(
                |p| matches!(p, PlaneSource::Channel { channel, .. } if doc.channel_info(*channel).is_some()),
            );
            let needed = if reads { 8 * n } else { 4 * n };
            if needed > max_working_bytes {
                return Err(ExportError::WorkingBudgetExceeded {
                    needed,
                    allowed: max_working_bytes,
                });
            }
            let mut out = vec![0u8; 4 * n as usize];
            for (k, plane) in planes.iter().enumerate() {
                let fixed = match plane {
                    PlaneSource::Zero => Some(0u8),
                    PlaneSource::One => Some(255),
                    // 無いチャンネルは 3D ビューと同じく 1
                    PlaneSource::Channel { channel, .. }
                        if doc.channel_info(*channel).is_none() =>
                    {
                        Some(255)
                    }
                    PlaneSource::Channel { .. } => None,
                };
                if let Some(v) = fixed {
                    for p in out.as_chunks_mut::<4>().0 {
                        p[k] = v;
                    }
                }
            }
            // 同じチャンネルは 1 回だけ合成し、そのチャンネルを読む成分を全部書いてから捨てる（合成を同時に 2 つ持たない）
            let mut done: Vec<Channel> = Vec::new();
            for plane in planes.iter() {
                let PlaneSource::Channel { channel, .. } = plane else {
                    continue;
                };
                if done.contains(channel) || doc.channel_info(*channel).is_none() {
                    continue;
                }
                done.push(*channel);
                let values = channel_values(doc, *channel, max_working_bytes - 4 * n)?;
                for (k, p) in planes.iter().enumerate() {
                    if let PlaneSource::Channel {
                        channel: c,
                        component,
                    } = p
                    {
                        if c == channel {
                            let at = (*component).min(3) as usize;
                            for (o, s) in out
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .zip(values.as_chunks::<4>().0)
                            {
                                o[k] = s[at];
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
        TextureSource::Image(_) => {
            Err(ExportError::InvalidArgument("プロジェクトの画像のスロット"))
        }
    }
}

