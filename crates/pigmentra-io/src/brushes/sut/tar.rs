//! 素材（`MaterialFile.FileData`）の中の無圧縮 tar の最小の読み手。
//!
//! 信頼できない入力なので、ファイルに触れず（メモリ上の切り出しだけを返す）、宣言された大きさはデータの残りに入ると確かめてから
//! 使い、項目の数に上限を置き、壊れていればそこまでの項目で止める（パニックしない）。pax・GNU の拡張ヘッダーは、長い名前
//! （`L`）だけを使い、残りは読み飛ばす。

#[doc(hidden)]
pub const BLOCK: usize = 512;

/// 1 つの tar から数える項目の上限。
pub(super) const MAX_ENTRIES: usize = 4096;

/// 長い名前の上限（バイト）。
const MAX_NAME: usize = 1024;

#[doc(hidden)]
pub struct Entry<'a> {
    pub name: String,
    pub data: &'a [u8],
}

/// 8 進数の欄（NUL か空白で終わる）。読めなければ None。
fn octal(field: &[u8]) -> Option<u64> {
    let text: Vec<u8> = field
        .iter()
        .copied()
        .skip_while(|&b| b == b' ')
        .take_while(|&b| (b'0'..=b'7').contains(&b))
        .collect();
    if text.is_empty() {
        // 全部が空白・NUL の欄は 0
        return field.iter().all(|&b| b == 0 || b == b' ').then_some(0);
    }
    if text.len() > 22 {
        return None;
    }
    let mut value: u64 = 0;
    for b in text {
        value = value.checked_mul(8)?.checked_add((b - b'0') as u64)?;
    }
    Some(value)
}

fn checksum_ok(block: &[u8]) -> bool {
    let Some(stored) = octal(&block[148..156]) else {
        return false;
    };
    let sum: u64 = block
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            if (148..156).contains(&i) {
                b' ' as u64
            } else {
                b as u64
            }
        })
        .sum();
    sum == stored
}

fn text(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// 先頭が tar のヘッダーか（検査の合計が合う）。
#[doc(hidden)]
pub fn looks_like_tar(data: &[u8]) -> bool {
    data.len() >= BLOCK && data[..BLOCK].iter().any(|&b| b != 0) && checksum_ok(&data[..BLOCK])
}

/// 普通のファイルの項目を、壊れた所までの分だけ返す。
#[doc(hidden)]
pub fn entries(data: &[u8]) -> Vec<Entry<'_>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut long_name: Option<String> = None;
    let mut headers = 0usize;
    while headers < MAX_ENTRIES {
        let Some(block) = data.get(pos..pos + BLOCK) else {
            break;
        };
        if block.iter().all(|&b| b == 0) || !checksum_ok(block) {
            break;
        }
        headers += 1;
        let Some(size) = octal(&block[124..136]) else {
            break;
        };
        let start = pos + BLOCK;
        let Some(end) = usize::try_from(size)
            .ok()
            .and_then(|size| start.checked_add(size))
            .filter(|&end| end <= data.len())
        else {
            break;
        };
        let body = &data[start..end];
        match block[156] {
            0 | b'0' => {
                let mut name = text(&block[0..100]);
                if &block[257..262] == b"ustar" {
                    let prefix = text(&block[345..500]);
                    if !prefix.is_empty() {
                        name = format!("{prefix}/{name}");
                    }
                }
                out.push(Entry {
                    name: long_name.take().unwrap_or(name),
                    data: body,
                });
            }
            b'L' => {
                long_name = Some(text(&body[..body.len().min(MAX_NAME)]));
            }
            _ => long_name = None,
        }
        let padded = (size as usize).div_ceil(BLOCK).checked_mul(BLOCK);
        match padded.and_then(|p| start.checked_add(p)) {
            Some(next) => pos = next,
            None => break,
        }
    }
    out
}
