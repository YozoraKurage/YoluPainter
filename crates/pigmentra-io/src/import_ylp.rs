//! YoluPainter の `.ylp` プロジェクトファイルを Pigmentra の [`Project`] へ変換して読み込む。
//!
//! 元の `.ylp` ファイルは読み取り専用で開き、ディスク上のファイルは変更しない。
//! 形式 1〜8（ZIP / ZIP64、`.ylsmart`・`.ylbrush`・棚の PNG 画像・選択範囲・名前付き選択範囲・
//! メッシュマップ・手動 ID 色トレーラーを含む）を無損失で変換する。

use crate::{
    archive::{self, Archive},
    check, hash, is_hash,
    package::{Blob, Files, Limits, Package},
    Error, Project, Result, MAX_ENTRY_BYTES,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

const YLP_MIME: &str = "application/x-yolupainter";
const YLP_PREFIX: &str = "YOLUPAINTER-YLP-";
const YLSMART_MIME: &str = "application/x-yolupainter-smart";
const YLSMART_PREFIX: &str = "YOLUPAINTER-SMART-";
const YLBRUSH_MIME: &str = "application/x-yolupainter-brush";
const YLBRUSH_PREFIX: &str = "YOLUPAINTER-BRUSH-";

const PGSMART_MIME: &str = "application/x-pigmentra-smart";
const PGSMART_PREFIX: &str = "PIGMENTRA-SMART-";
const PGBRUSH_MIME: &str = "application/x-pigmentra-brush";
const PGBRUSH_PREFIX: &str = "PIGMENTRA-BRUSH-";

/// 末尾に付きうる `manual_id_colors` トレーラーの最大バイト数（`YLID` 4 + count 4 + len 4 + hash 64 + 4096 * 8）。
const MAX_TRAILER_BYTES: usize = 4 + 4 + 4 + 64 + 4096 * 8;

/// ディスク上の `.ylp` ファイルを読み込み、Pigmentra の [`Project`] へ変換する。
pub fn open_ylp(path: &Path, limits: &Limits) -> Result<Project> {
    let pkg = Package::open_profile(path, limits, YLP_MIME, YLP_PREFIX)?;
    convert_package(pkg)
}

/// メモリ上の `.ylp` バイト列を読み込み、Pigmentra の [`Project`] へ変換する。
pub fn read_ylp_bytes(bytes: &[u8], limits: &Limits) -> Result<Project> {
    let pkg = Package::read_bytes_profile(bytes, limits, YLP_MIME, YLP_PREFIX)?;
    convert_package(pkg)
}

fn convert_package(pkg: Package) -> Result<Project> {
    let level = pkg.level;
    let mut new_files: Files = BTreeMap::new();
    // resources/<old_hash>.* -> (new_hash, Option<new_len>)
    let mut resource_map: HashMap<String, (String, Option<usize>)> = HashMap::new();
    // sets/<id>/selection-<old32>.bin -> new32
    let mut saved_sel_map: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut pending_resources_json: Option<Blob> = None;
    let mut pending_selections_json: Vec<(String, String, Blob)> = Vec::new();

    for (name, blob) in pkg.files {
        if name == "ylp.json" {
            new_files.insert("pgt.json".into(), blob);
            continue;
        }
        if name == "resources.json" {
            pending_resources_json = Some(blob);
            continue;
        }
        if let Some(rest) = name.strip_prefix("resources/") {
            if let Some(old_hash) = rest.strip_suffix(".ylsmart") {
                let bytes = blob.bytes()?;
                let converted = convert_ylsmart(&bytes, 0)?;
                let new_hash = hash(&converted);
                let new_len = converted.len();
                resource_map.insert(old_hash.to_owned(), (new_hash.clone(), Some(new_len)));
                new_files.insert(
                    format!("resources/{new_hash}.pgsmart"),
                    Blob::from(converted),
                );
                continue;
            }
            if let Some(old_hash) = rest.strip_suffix(".ylbrush") {
                let bytes = blob.bytes()?;
                let converted = convert_ylbrush(&bytes)?;
                let new_hash = hash(&converted);
                let new_len = converted.len();
                resource_map.insert(old_hash.to_owned(), (new_hash.clone(), Some(new_len)));
                new_files.insert(
                    format!("resources/{new_hash}.pgbrush"),
                    Blob::from(converted),
                );
                continue;
            }
            if let Some(old_hash) = rest.strip_suffix(".png") {
                let bytes = blob.bytes()?;
                let new_hash = convert_shelf_png_hash(&bytes, old_hash)?;
                resource_map.insert(old_hash.to_owned(), (new_hash.clone(), None));
                new_files.insert(format!("resources/{new_hash}.png"), Blob::from(bytes));
                continue;
            }
        }
        if let Some((set_id, leaf)) = archive::split_set(&name) {
            if leaf == "selections.json" {
                pending_selections_json.push((set_id.to_owned(), name, blob));
                continue;
            }
            if let Some(old_id) = leaf
                .strip_prefix("selection-")
                .and_then(|s| s.strip_suffix(".bin"))
            {
                if old_id.len() == 32 && old_id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    let bytes = blob.bytes()?;
                    let converted = convert_selection_bytes(&bytes);
                    let new_id = hash(&converted)[..32].to_owned();
                    saved_sel_map
                        .entry(set_id.to_owned())
                        .or_default()
                        .insert(old_id.to_owned(), new_id.clone());
                    new_files.insert(
                        format!("sets/{set_id}/selection-{new_id}.bin"),
                        Blob::from(converted),
                    );
                    continue;
                }
            }
            if leaf == "selection.bin" {
                let bytes = blob.bytes()?;
                new_files.insert(name, Blob::from(convert_selection_bytes(&bytes)));
                continue;
            }
            if leaf.starts_with("meshmap-") && leaf.ends_with(".bin") {
                let bytes = blob.bytes()?;
                new_files.insert(name, Blob::from(convert_meshmap_bytes(&bytes)));
                continue;
            }
            if is_utpaint_leaf(leaf) {
                new_files.insert(name, convert_utpaint_blob(blob)?);
                continue;
            }
        } else {
            if name == "selection.bin" {
                let bytes = blob.bytes()?;
                new_files.insert(name, Blob::from(convert_selection_bytes(&bytes)));
                continue;
            }
            if name.starts_with("meshmap-") && name.ends_with(".bin") {
                let bytes = blob.bytes()?;
                new_files.insert(name, Blob::from(convert_meshmap_bytes(&bytes)));
                continue;
            }
            if is_utpaint_leaf(&name) {
                new_files.insert(name, convert_utpaint_blob(blob)?);
                continue;
            }
        }
        new_files.insert(name, blob);
    }

    if let Some(rj_blob) = pending_resources_json {
        let bytes = rj_blob.bytes()?;
        let updated = rewrite_resources_json(&bytes, &resource_map)?;
        new_files.insert("resources.json".into(), Blob::from(updated));
    }

    for (set_id, entry_name, sj_blob) in pending_selections_json {
        let bytes = sj_blob.bytes()?;
        let updated = if let Some(map) = saved_sel_map.get(&set_id) {
            rewrite_selections_json(&bytes, map)
        } else {
            bytes.to_vec()
        };
        new_files.insert(entry_name, Blob::from(updated));
    }

    let converted_pkg = Package::build(new_files, level)?;
    Project::from_converted_package(converted_pkg)
}

fn is_utpaint_leaf(leaf: &str) -> bool {
    leaf == "document.utpaint"
        || leaf == "layers.utpaint"
        || leaf
            .strip_prefix("document.utpaint.")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn convert_selection_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if out.starts_with(b"YLSL") {
        out[..4].copy_from_slice(b"PGSL");
    }
    out
}

fn convert_meshmap_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if out.starts_with(b"YLPMMAP\0") {
        out[..8].copy_from_slice(b"PGTMMAP\0");
    }
    out
}

/// 末尾の `manual_id_colors` トレーラーが `YLID` なら厳密に検証して `PGID` へ書き換える。
/// トレーラーが無い文書はそのまま（ファイル位置のまま）返し、大きな文書をメモリに展開しない。
fn convert_utpaint_blob(blob: Blob) -> Result<Blob> {
    // 末尾 MAX_TRAILER_BYTES バイトだけリングバッファで読んで YLID トレーラーの有無を確認する
    let len = blob.len();
    if len < 84 {
        return Ok(blob);
    }
    if let Some(mem) = blob.in_memory() {
        return Ok(match rewrite_utpaint_trailer(mem) {
            Some(rewritten) => Blob::from(rewritten),
            None => blob,
        });
    }
    let tail = read_tail(&blob, MAX_TRAILER_BYTES)?;
    if find_ylid_trailer_offset(&tail).is_none() {
        return Ok(blob);
    }
    let bytes = blob.bytes()?;
    Ok(match rewrite_utpaint_trailer(&bytes) {
        Some(rewritten) => Blob::from(rewritten),
        None => blob,
    })
}

fn read_tail(blob: &Blob, max_tail: usize) -> Result<Vec<u8>> {
    let mut reader = blob.reader()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > max_tail * 2 {
            let drain = buf.len() - max_tail;
            buf.drain(..drain);
        }
    }
    if buf.len() > max_tail {
        let drain = buf.len() - max_tail;
        buf.drain(..drain);
    }
    Ok(buf)
}

fn rewrite_utpaint_trailer(bytes: &[u8]) -> Option<Vec<u8>> {
    let tail_start = bytes.len().saturating_sub(MAX_TRAILER_BYTES);
    let rel = find_ylid_trailer_offset(&bytes[tail_start..])?;
    let abs = tail_start + rel;
    let mut out = bytes.to_vec();
    out[abs..abs + 4].copy_from_slice(b"PGID");
    Some(out)
}

/// `tail` の末尾に収まる有効な `YLID` `manual_id_colors` ブロックの先頭オフセットを返す。
fn find_ylid_trailer_offset(tail: &[u8]) -> Option<usize> {
    // 構造: "YLID"(4) + count(i32, 1..=4096) + binding_len(i32 == 64) + binding(64 hex) + count * (part i32, rgb i32)
    let fixed = 4 + 4 + 4 + 64;
    if tail.len() < fixed + 8 {
        return None;
    }
    let max_n = ((tail.len() - fixed) / 8).min(4096);
    for n in 1..=max_n {
        let start = tail.len() - (fixed + n * 8);
        if &tail[start..start + 4] != b"YLID" {
            continue;
        }
        let count = i32::from_le_bytes(tail[start + 4..start + 8].try_into().ok()?);
        if count != n as i32 {
            continue;
        }
        let blen = i32::from_le_bytes(tail[start + 8..start + 12].try_into().ok()?);
        if blen != 64 {
            continue;
        }
        let Ok(binding) = std::str::from_utf8(&tail[start + 12..start + 76]) else {
            continue;
        };
        if !is_hash(binding) {
            continue;
        }
        let mut prev = -1i32;
        let mut valid = true;
        for i in 0..n {
            let at = start + 76 + i * 8;
            let part = i32::from_le_bytes(tail[at..at + 4].try_into().ok()?);
            let rgb = i32::from_le_bytes(tail[at + 4..at + 8].try_into().ok()?);
            if !(0..=3_999_999).contains(&part) || part <= prev || !(0..=0x00ff_ffff).contains(&rgb)
            {
                valid = false;
                break;
            }
            prev = part;
        }
        if valid {
            return Some(start);
        }
    }
    None
}

fn convert_ylsmart(bytes: &[u8], depth: usize) -> Result<Vec<u8>> {
    check(depth < 4, "スマート素材の入れ子が深すぎます")?;
    let archive = Archive::read_profile(bytes, YLSMART_MIME, YLSMART_PREFIX, 1)?;
    let mut new_entries: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
    let mut res_map: HashMap<String, (String, Option<usize>)> = HashMap::new();
    let mut pending_rj: Option<Arc<[u8]>> = None;

    for (name, data) in archive.entries() {
        if name == "resources.json" {
            pending_rj = Some(data.clone());
            continue;
        }
        if name == "layers.utpaint" {
            let out = rewrite_utpaint_trailer(data)
                .map(Arc::from)
                .unwrap_or_else(|| data.clone());
            new_entries.insert(name.clone(), out);
            continue;
        }
        if let Some(rest) = name.strip_prefix("resources/") {
            if let Some(old_hash) = rest.strip_suffix(".ylsmart") {
                let converted = convert_ylsmart(data, depth + 1)?;
                let new_hash = hash(&converted);
                let new_len = converted.len();
                res_map.insert(old_hash.to_owned(), (new_hash.clone(), Some(new_len)));
                new_entries.insert(
                    format!("resources/{new_hash}.pgsmart"),
                    Arc::from(converted),
                );
                continue;
            }
            if let Some(old_hash) = rest.strip_suffix(".ylbrush") {
                let converted = convert_ylbrush(data)?;
                let new_hash = hash(&converted);
                let new_len = converted.len();
                res_map.insert(old_hash.to_owned(), (new_hash.clone(), Some(new_len)));
                new_entries.insert(
                    format!("resources/{new_hash}.pgbrush"),
                    Arc::from(converted),
                );
                continue;
            }
            if let Some(old_hash) = rest.strip_suffix(".png") {
                let new_hash = convert_shelf_png_hash(data, old_hash)?;
                res_map.insert(old_hash.to_owned(), (new_hash.clone(), None));
                new_entries.insert(format!("resources/{new_hash}.png"), data.clone());
                continue;
            }
        }
        new_entries.insert(name.clone(), data.clone());
    }

    if let Some(rj) = pending_rj {
        let updated = rewrite_resources_json(&rj, &res_map)?;
        new_entries.insert("resources.json".into(), Arc::from(updated));
    }

    Archive::build(new_entries, 1, PGSMART_MIME, PGSMART_PREFIX)?.to_bytes()
}

fn convert_ylbrush(bytes: &[u8]) -> Result<Vec<u8>> {
    let archive = Archive::read_profile(bytes, YLBRUSH_MIME, YLBRUSH_PREFIX, 1)?;
    let entries = archive.entries().clone();
    Archive::build(entries, 1, PGBRUSH_MIME, PGBRUSH_PREFIX)?.to_bytes()
}

fn convert_shelf_png_hash(png_bytes: &[u8], expected_ylp_hash: &str) -> Result<String> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_limits(png::Limits {
        bytes: MAX_ENTRY_BYTES,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|e| Error::InvalidData(format!("PNGが不正です: {e}")))?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    check(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "PNGはRGBA8である必要があります",
    )?;
    check(
        info.animation_control.is_none(),
        "アニメーションPNGは未対応です",
    )?;
    let len = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| Error::Budget("PNGの寸法が過大です".into()))?;
    check(len <= MAX_ENTRY_BYTES, "PNGの寸法が上限を超えています")?;
    let mut rgba = vec![0u8; len];
    let frame = reader
        .next_frame(&mut rgba)
        .map_err(|e| Error::InvalidData(format!("PNGの復号に失敗しました: {e}")))?;
    check(frame.buffer_size() == len, "PNGの復号長が不正です")?;
    reader
        .finish()
        .map_err(|e| Error::InvalidData(format!("PNG終端が不正です: {e}")))?;

    let old_hash = rgba_domain_hash(b"YLPRGBA8", w, h, &rgba);
    check(
        old_hash == expected_ylp_hash,
        "画像の画素ハッシュが一致しません",
    )?;
    Ok(rgba_domain_hash(b"PGTRGBA8", w, h, &rgba))
}

fn rgba_domain_hash(domain: &[u8; 8], w: u32, h: u32, rgba: &[u8]) -> String {
    let mut sha = Sha256::new();
    sha.update(domain);
    sha.update(w.to_le_bytes());
    sha.update(h.to_le_bytes());
    for row in rgba.chunks_exact(w as usize * 4).rev() {
        sha.update(row);
    }
    format!("{:x}", sha.finalize())
}

fn rewrite_resources_json(
    bytes: &[u8],
    map: &HashMap<String, (String, Option<usize>)>,
) -> Result<Vec<u8>> {
    let mut value: Value = serde_json::from_slice(bytes)?;
    if let Some(arr) = value.get_mut("resources").and_then(Value::as_array_mut) {
        for item in arr {
            let Some(old_c) = item
                .get("content")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            if let Some((new_h, new_len)) = map.get(&old_c) {
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("content".into(), Value::String(new_h.clone()));
                    if let Some(len) = new_len {
                        if obj.contains_key("length") {
                            obj.insert("length".into(), Value::from(*len as u64));
                        }
                    }
                }
            }
        }
    }
    Ok(serde_json::to_vec(&value)?)
}

fn rewrite_selections_json(bytes: &[u8], map: &HashMap<String, String>) -> Vec<u8> {
    let Ok(mut value) = serde_json::from_slice::<Value>(bytes) else {
        return bytes.to_vec();
    };
    if let Some(arr) = value.get_mut("selections").and_then(Value::as_array_mut) {
        for item in arr {
            let Some(old_c) = item
                .get("content")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            if let Some(new_c) = map.get(&old_c) {
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("content".into(), Value::String(new_c.clone()));
                }
            }
        }
    }
    serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Archive, WriterInfo};
    use pigmentra_core::{Channel, Document, Rgba8, SelectionMask};

    /// テスト用: 既存の `.pgt` バイト列から逆変換して本物と同等の `.ylp` バイト列を組み立てる。
    fn make_synthetic_ylp_from_pgt(pgt_bytes: &[u8]) -> Vec<u8> {
        let pkg = Package::read_bytes(pgt_bytes, &Limits::default()).unwrap();
        let mut ylp_files: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        let mut res_map: HashMap<String, (String, Option<usize>)> = HashMap::new();
        let mut sel_map: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut pending_rj: Option<Vec<u8>> = None;
        let mut pending_sj: Vec<(String, String, Vec<u8>)> = Vec::new();

        for (name, blob) in pkg.files {
            let bytes = blob.bytes().unwrap();
            if name == "pgt.json" {
                ylp_files.insert("ylp.json".into(), bytes);
                continue;
            }
            if name == "resources.json" {
                pending_rj = Some(bytes.to_vec());
                continue;
            }
            if let Some(rest) = name.strip_prefix("resources/") {
                if let Some(old_h) = rest.strip_suffix(".pgsmart") {
                    let a = Archive::read_profile(&bytes, PGSMART_MIME, PGSMART_PREFIX, 1).unwrap();
                    let smart_ylp =
                        Archive::build(a.entries().clone(), 1, YLSMART_MIME, YLSMART_PREFIX)
                            .unwrap()
                            .to_bytes()
                            .unwrap();
                    let new_h = hash(&smart_ylp);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), Some(smart_ylp.len())));
                    ylp_files.insert(format!("resources/{new_h}.ylsmart"), Arc::from(smart_ylp));
                    continue;
                }
                if let Some(old_h) = rest.strip_suffix(".pgbrush") {
                    let a = Archive::read_profile(&bytes, PGBRUSH_MIME, PGBRUSH_PREFIX, 1).unwrap();
                    let brush_ylp =
                        Archive::build(a.entries().clone(), 1, YLBRUSH_MIME, YLBRUSH_PREFIX)
                            .unwrap()
                            .to_bytes()
                            .unwrap();
                    let new_h = hash(&brush_ylp);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), Some(brush_ylp.len())));
                    ylp_files.insert(format!("resources/{new_h}.ylbrush"), Arc::from(brush_ylp));
                    continue;
                }
                if let Some(old_h) = rest.strip_suffix(".png") {
                    let dec = png::Decoder::new(Cursor::new(&bytes));
                    let mut r = dec.read_info().unwrap();
                    let (w, h) = (r.info().width, r.info().height);
                    let mut rgba = vec![0u8; w as usize * h as usize * 4];
                    r.next_frame(&mut rgba).unwrap();
                    let new_h = rgba_domain_hash(b"YLPRGBA8", w, h, &rgba);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), None));
                    ylp_files.insert(format!("resources/{new_h}.png"), bytes);
                    continue;
                }
            }
            let mut v = bytes.to_vec();
            if let Some((set_id, leaf)) = archive::split_set(&name) {
                if leaf == "selections.json" {
                    pending_sj.push((set_id.to_owned(), name, v));
                    continue;
                }
                if let Some(old_id) = leaf
                    .strip_prefix("selection-")
                    .and_then(|s| s.strip_suffix(".bin"))
                {
                    if v.starts_with(b"PGSL") {
                        v[..4].copy_from_slice(b"YLSL");
                    }
                    let new_id = hash(&v)[..32].to_owned();
                    sel_map
                        .entry(set_id.to_owned())
                        .or_default()
                        .insert(old_id.to_owned(), new_id.clone());
                    ylp_files.insert(
                        format!("sets/{set_id}/selection-{new_id}.bin"),
                        Arc::from(v),
                    );
                    continue;
                }
            }
            if name.ends_with("selection.bin") && v.starts_with(b"PGSL") {
                v[..4].copy_from_slice(b"YLSL");
            } else if name.contains("meshmap-") && v.starts_with(b"PGTMMAP\0") {
                v[..8].copy_from_slice(b"YLPMMAP\0");
            }
            ylp_files.insert(name, Arc::from(v));
        }

        if let Some(rj) = pending_rj {
            let updated = rewrite_resources_json(&rj, &res_map).unwrap();
            ylp_files.insert("resources.json".into(), Arc::from(updated));
        }
        for (set_id, entry_name, sj) in pending_sj {
            let updated = sel_map
                .get(&set_id)
                .map(|m| rewrite_selections_json(&sj, m))
                .unwrap_or(sj);
            ylp_files.insert(entry_name, Arc::from(updated));
        }

        Archive::build(ylp_files, pkg.level.min(3), YLP_MIME, YLP_PREFIX)
            .unwrap()
            .to_bytes()
            .unwrap()
    }

    #[test]
    fn imports_all_fixture_formats_including_shelf_smart_brush_and_meshmaps() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for name in [
            "format1.pgt",
            "format2.pgt",
            "format3.pgt",
            "format4.pgt",
            "format5.pgt",
            "format6.pgt",
        ] {
            let pgt_bytes = std::fs::read(fixtures.join(name)).unwrap();
            let orig = Project::read(&pgt_bytes).unwrap();
            let ylp_bytes = make_synthetic_ylp_from_pgt(&pgt_bytes);
            // 通常の Project::read は .ylp を受けない
            assert!(
                Project::read(&ylp_bytes).is_err(),
                "{name}: .ylp は .pgt として読まれない"
            );
            // import_ylp_bytes は無損失で取り込める
            let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
            assert_eq!(imported.sets().len(), orig.sets().len(), "{name}");
            assert_eq!(imported.resources().len(), orig.resources().len(), "{name}");
            // 取り込んだプロジェクトを .pgt として保存し直して開き直せる
            let saved = imported.to_bytes().unwrap();
            let reopened = Project::read(&saved).unwrap();
            assert_eq!(reopened.sets().len(), orig.sets().len(), "{name}");
        }
    }

    #[test]
    fn imports_format8_ylp_with_saved_selections_and_pixels() {
        let mut doc = Document::new(8, 8).unwrap();
        let layer = doc.add_layer("Paint").unwrap();
        doc.set_pixel(layer, 2, 3, Rgba8::new(200, 100, 50, 255))
            .unwrap();
        let mask = SelectionMask::rectangle(&doc, 1, 1, 4, 4);
        doc.restore_selection(Some(mask.clone())).unwrap();
        let sel = crate::Selection::from_core(&mask).unwrap();

        let writer = WriterInfo {
            app: "YoluPainter".into(),
            version: "0.4.0".into(),
            unity: "standalone".into(),
        };
        let native = crate::NativeDocument::from_core(&doc).unwrap();
        let p = Project::create(
            writer,
            &[crate::SetSpec {
                id: "11111111-1111-4111-8111-111111111111".into(),
                name: "Main".into(),
                materials: vec![crate::MaterialRef::PendingSlot(0)],
                document: Some(native.into()),
                composites: Vec::new(),
            }],
            "11111111-1111-4111-8111-111111111111",
        )
        .unwrap();
        let p = p
            .with_saved_selections(
                "11111111-1111-4111-8111-111111111111",
                &[crate::saved_selections::SavedSelection {
                    name: "Hair".into(),
                    selection: sel,
                }],
            )
            .unwrap();
        let pgt_bytes = p.to_bytes().unwrap();
        let ylp_bytes = make_synthetic_ylp_from_pgt(&pgt_bytes);

        let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
        assert_eq!(imported.info().format, 8);
        let restored_doc = imported.sets()[0].document.to_core().unwrap();
        assert_eq!(
            restored_doc
                .layer(restored_doc.layers()[0].id())
                .unwrap()
                .surface(Channel::Color)
                .unwrap()
                .pixel(2, 3)
                .unwrap(),
            Rgba8::new(200, 100, 50, 255)
        );
        let saved_sels = imported
            .saved_selections("11111111-1111-4111-8111-111111111111")
            .unwrap();
        assert_eq!(saved_sels.items.len(), 1);
        assert_eq!(saved_sels.items[0].name, "Hair");
        assert!(saved_sels.skipped.is_empty());
    }

    /// YoluPainter 0.7.0 の CLI が実際に保存した .ylp（形式7、塗りつぶしレイヤーを足した物）
    #[test]
    fn imports_a_ylp_written_by_yolupainter_0_7_0() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/yolupainter-0.7.0.ylp");
        let ylp_bytes = std::fs::read(&path).unwrap();
        assert!(Project::read(&ylp_bytes).is_err());
        let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
        assert_eq!(imported.sets().len(), 3);
        let current = imported
            .sets()
            .iter()
            .find(|s| s.id == "bee15f3b-5294-49cc-9dba-a48e4c87b4e6")
            .unwrap();
        let doc = current.document.to_core().unwrap();
        assert!(doc.layers().iter().any(|l| l.name() == "Base"));
        let reopened = Project::read(&imported.to_bytes().unwrap()).unwrap();
        assert_eq!(reopened.sets().len(), 3);
    }

    #[test]
    fn rewrites_ylid_trailer_without_touching_normal_bytes() {
        let mut doc = b"DOTPAINT...some-pixels...YLID-not-a-trailer...".to_vec();
        assert!(rewrite_utpaint_trailer(&doc).is_none());

        let binding = "a".repeat(64);
        let trailer_at = doc.len();
        doc.extend_from_slice(b"YLID");
        doc.extend_from_slice(&2i32.to_le_bytes());
        doc.extend_from_slice(&64i32.to_le_bytes());
        doc.extend_from_slice(binding.as_bytes());
        doc.extend_from_slice(&0i32.to_le_bytes());
        doc.extend_from_slice(&0x0011_2233i32.to_le_bytes());
        doc.extend_from_slice(&5i32.to_le_bytes());
        doc.extend_from_slice(&0x0044_5566i32.to_le_bytes());

        let rewritten = rewrite_utpaint_trailer(&doc).unwrap();
        assert_eq!(&rewritten[..trailer_at], &doc[..trailer_at]);
        assert_eq!(&rewritten[trailer_at..trailer_at + 4], b"PGID");
        assert_eq!(&rewritten[trailer_at + 4..], &doc[trailer_at + 4..]);
    }

    #[test]
    fn rejects_pgt_and_corrupted_bytes_as_ylp() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let pgt_bytes = std::fs::read(fixtures.join("format4.pgt")).unwrap();
        assert!(Project::import_ylp_bytes(&pgt_bytes, &Limits::default()).is_err());
        assert!(Project::import_ylp_bytes(b"not a zip", &Limits::default()).is_err());
    }
}
