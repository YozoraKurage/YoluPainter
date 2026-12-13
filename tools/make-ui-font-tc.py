#!/usr/bin/env python3
"""画面のフォントの繁體中文（台灣）の補い（`PigmentraUITC-*.ttf`）を、Noto Sans TC から作り直す。

画面のフォント BIZ UDPGothic（日本語）は、繁體中文の字の一部（「值」「內」「說」「啟」「產」など）を持たない。egui の既定のフォントにも
漢字は無いので、そのままでは空白になる。そこで、Big5 の常用字（第一字面 A440〜C67E）と `locales/zh-TW/*.ftl` に出てくる字のうち、
BIZ UDPGothic に無いものだけを Noto Sans TC（SIL Open Font License 1.1）から抜き出し、画面のフォントの後ろに置く
（`crates/pigmentra-app/src/ui/fonts.rs`）。BIZ UDPGothic が持つ字は、今までどおり BIZ UDPGothic の字形で出る。

原本は google/fonts の可変フォント `ofl/notosanstc/NotoSansTC[wght].ttf`（コミットと SHA-256 を下に固定）。太さ 400 と 700 の
静的な字形にしてから抜き出す。縦の寸法は、漢字の字面（Noto Sans TC の表意文字の枠は -120〜880）が BIZ UDPGothic の行
（ascent 1802・descent 246・1 em = 2048、つまり 0.88 と 0.12）と同じ所に来るよう、ascent 880・descent 120・lineGap 0 にそろえる。

派生のフォントは SIL Open Font License 1.1 のまま。原本の著作権表記・許諾の文は name 表に残し、フォントの名前だけ変える
（原本の許諾は「Source」を予約フォント名にしている。「Noto」は Google の商標）。

使い方（リポジトリの根から）:
    python3 tools/make-ui-font-tc.py                    # 原本を落として、crates/pigmentra-app/assets/fonts/ の 2 つを書き直す
    python3 tools/make-ui-font-tc.py --source <ttf>     # 手元の原本を使う（SHA-256 は確かめる）
    python3 tools/make-ui-font-tc.py --check            # 書き直した結果が、置いてある 2 つとバイト単位で同じかを確かめる（変えない）

fontTools（`pip install fonttools==4.65.0`）が要る。結果は fontTools の版で変わることがあり、SHA-256 は `tools/licenses-reviewed.json` に固定してある。
"""
import argparse
import hashlib
import io
from pathlib import Path
import sys
import urllib.request

import fontTools
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FONTTOOLS_VERSION = '4.65.0'
if fontTools.version != FONTTOOLS_VERSION:
    sys.exit(
        f'fontTools {FONTTOOLS_VERSION} が要ります（今は {fontTools.version}）。版が違うと書き出すバイトが変わり、'
        f'tools/licenses-reviewed.json の SHA-256 と合わなくなります: pip install fonttools=={FONTTOOLS_VERSION}'
    )

ROOT = Path(__file__).resolve().parents[1]
FONTS = ROOT / 'crates/pigmentra-app/assets/fonts'
LOCALES = ROOT / 'crates/pigmentra-app/locales/zh-TW'

SOURCE_COMMIT = '3be1884c48c3e45b52ecc725676a08f87776373e'
SOURCE_URL = f'https://raw.githubusercontent.com/google/fonts/{SOURCE_COMMIT}/ofl/notosanstc/NotoSansTC%5Bwght%5D.ttf'
SOURCE_SHA256 = '864727d210d54f2537bbe23b3a839436c3992af72de9322af5270897246bd44f'

# 太さの名前・可変フォントの wght・隣の BIZ UDPGothic
FACES = [('Regular', 400, 'BIZUDPGothic-Regular.ttf'), ('Bold', 700, 'BIZUDPGothic-Bold.ttf')]

# 1 em = 1000 の単位で、BIZ UDPGothic の行と同じ縦の寸法（1802 / 2048 ≒ 0.88・246 / 2048 ≒ 0.12）
ASCENT, DESCENT = 880, 120


def big5_common() -> set[int]:
    """Big5 の常用字（第一字面 A440〜C67E）。"""
    out = set()
    for lead in range(0xA4, 0xC7):
        for trail in [*range(0x40, 0x7F), *range(0xA1, 0xFF)]:
            try:
                text = bytes([lead, trail]).decode('big5')
            except UnicodeDecodeError:
                continue
            if lead == 0xC6 and trail > 0x7E:
                continue
            out.update(ord(c) for c in text)
    return out


def locale_chars() -> set[int]:
    out = set()
    for path in sorted(LOCALES.glob('*.ftl')):
        out.update(ord(c) for c in path.read_text(encoding='utf-8') if ord(c) > 0x7F)
    return out


def needed(neighbour: Path, available: set[int]) -> list[int]:
    """BIZ UDPGothic に無く、原本にある字。"""
    have = set(TTFont(str(neighbour), lazy=True).getBestCmap())
    return sorted(c for c in (big5_common() | locale_chars()) if c not in have and c in available)


def make(source: bytes, weight: int, neighbour: Path) -> bytes:
    font = TTFont(io.BytesIO(source))
    font = instancer.instantiateVariableFont(font, {'wght': weight}, updateFontNames=False)
    unicodes = needed(neighbour, set(font.getBestCmap()))
    options = subset.Options()
    options.hinting = False
    options.layout_features = []       # 字形の置き換え（GSUB）・位置（GPOS）は要らない
    options.layout_closure = False
    options.notdef_outline = True
    options.name_IDs = ['*']
    options.name_languages = ['*']
    options.drop_tables += ['GSUB', 'GPOS', 'gasp', 'DSIG', 'meta', 'vmtx', 'vhea', 'VORG', 'STAT']
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=unicodes)
    subsetter.subset(font)
    metrics(font)
    rename(font)
    # 書き出しの時刻を head に入れない（同じ原本からは同じバイト）
    font.recalcTimestamp = False
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def metrics(font: TTFont) -> None:
    hhea, os2 = font['hhea'], font['OS/2']
    hhea.ascent, hhea.descent, hhea.lineGap = ASCENT, -DESCENT, 0
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = ASCENT, -DESCENT, 0
    os2.usWinAscent, os2.usWinDescent = ASCENT, DESCENT


def rename(font: TTFont) -> None:
    """名前の表: 著作権表記（0）・許諾（13・14）・版（5）は原本のまま、フォントの名前だけ変え、作り手（8・9）・商標（7）・URL（11・12）は外す。"""
    name = font['name']
    style = 'Bold' if font['OS/2'].usWeightClass >= 700 else 'Regular'
    family = 'Pigmentra UI TC'
    ps = f'PigmentraUITC-{style}'
    name.names = [r for r in name.names if r.nameID in (0, 5, 13, 14)]
    for name_id, text in [
        (1, family),
        (2, style),
        (3, f'{ps};derived-from-NotoSansTC-{SOURCE_COMMIT[:7]}'),
        (4, f'{family} {style}'),
        (6, ps),
        (10, 'Subset of Noto Sans TC: the Traditional Chinese characters that BIZ UDPGothic lacks.'),
    ]:
        name.setName(text, name_id, 3, 1, 0x409)


def source_bytes(path: str | None) -> bytes:
    if path:
        data = Path(path).read_bytes()
    else:
        with urllib.request.urlopen(SOURCE_URL) as response:
            data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != SOURCE_SHA256:
        sys.exit(f'原本の SHA-256 が違います: {digest}（{SOURCE_SHA256} のはず）')
    return data


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--source', help='手元の NotoSansTC[wght].ttf（無ければ google/fonts から落とす）')
    parser.add_argument('--check', action='store_true', help='置いてあるフォントと同じかを確かめるだけ')
    args = parser.parse_args()
    source = source_bytes(args.source)
    status = 0
    for face, weight, neighbour in FACES:
        target = FONTS / f'PigmentraUITC-{face}.ttf'
        data = make(source, weight, FONTS / neighbour)
        digest = hashlib.sha256(data).hexdigest()
        if args.check:
            same = target.is_file() and target.read_bytes() == data
            print(f"{'同じ' if same else '違う'}: {target.relative_to(ROOT).as_posix()} {digest}")
            status |= 0 if same else 1
        else:
            target.write_bytes(data)
            print(f'{target.relative_to(ROOT).as_posix()} {len(data)} バイト {digest}')
    return status


if __name__ == '__main__':
    sys.exit(main())
