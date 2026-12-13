# pigmentra-ops

外から文書を操作する命令の型と、画面なしで `.pgt` を操作するホストです。

- 命令（`Command`）・返事（`Reply`）・誤り（`OpError`）は serde の JSON で、命令の版を持ち、JSON Schema を型から作れます。
- 文書の命令は `pigmentra_core::Document` の上の関数（`doc_ops`）1 か所にあり、**1 つの命令が取り消しの 1 段**です。
- プロジェクトの命令（セットの一覧・文書の読み書き・書き出し・保存・見本）は `OpHost` に向けて書いてあります。ホストは、画面なしの
  `FileHost`（この crate）と、起動中のアプリの中のホストです。
- 壊す操作（削除・上書き保存・置き換え）は `confirm: true` が無ければ断ります。任意のコードを実行する命令はありません。

```rust,no_run
use pigmentra_ops::{execute, parse_command_str, FileHost, OpHost, PathPolicy};

fn main() -> Result<(), pigmentra_ops::OpError> {
    let mut host = FileHost::new(PathPolicy::current_dir().expect("今のフォルダ"));
    host.open("work/character.pgt".as_ref(), true)?;
    let command = parse_command_str(
        r#"{"command": "layer.set", "args": {"layer": "Base", "opacity": 0.5}}"#,
    )?;
    let reply = execute(&mut host, &command)?; // 取り消しの 1 段になる
    println!("{}", serde_json::to_string(&reply).unwrap());
    execute(&mut host, &parse_command_str(r#"{"command": "save", "args": {"confirm": true}}"#)?)?;
    Ok(())
}
```

## 命令の JSON

命令は `{"v": 1, "command": "<名前>", "args": {...}}` です。`v`（命令の版）と `args` は省けます（今の版・空）。引数の知らない欄は断ります。
返事は `{"reply": "<種類>", ...}`、誤りは `{"code": "<種類>", "message": {"ja": "...", "en": "..."}, "data": {...}}` です。

対象の指し方:

- **セット**（`set`）: ID か名前。省くと今のセット。
- **層**（`layer`、`above`、`parent`）: 32 桁の 16 進の ID か、名前（同じ名前が複数あれば `ambiguous` で、候補の ID を返します）。
- **チャンネル**: `Color`・`Roughness`・`Metallic`・`Height`・`Normal`・`Emission`、またはユーザーチャンネルの名前（大文字小文字は問いません）。番号でも指せます。
- **効果**: 効果の ID（`effect.add` の返事と `effect.get` に出ます）。
- **色**: `#rrggbb` か `#rrggbbaa`。

## 命令の一覧

「読む」は何も変えません。「編集」は文書を変え、取り消しの 1 段になります。「壊す」は `confirm: true` が要ります。「置き換え」は、置き換えるときだけ
`confirm: true` が要ります（新しいファイルには要りません）。

| 命令 | 引数（`set` は共通で省略可） | 返事 | 種類 |
|---|---|---|---|
| `doc.info` | なし | `doc` | 読む |
| `doc.open` | `path`、`confirm` | `doc` | 置き換え（開いていた文書の保存していない変更を捨てるとき） |
| `set.info` | `set` | `set` | 読む |
| `layer.get` | `layer` | `layer` | 読む |
| `layer.add` | `kind`（paint・fill・group・adjustment）、`name`、`above`、`fill`、`adjustment`、`channels` | `edited` | 編集 |
| `layer.delete` | `layer`、`confirm` | `edited` | 壊す |
| `layer.move` | `layer`、`parent`、`to_root`、`index` | `edited` | 編集 |
| `layer.set` | `layer`、`name`、`visible`、`opacity`、`blend_mode`、`clipping`、`locks`、`channels`、`fill`、`adjustment` | `edited` | 編集（全部で 1 段） |
| `mask.add` | `layer` | `edited` | 編集 |
| `mask.delete` | `layer`、`confirm` | `edited` | 壊す |
| `mask.set` | `layer`、`enabled`、`inverted`、`density` | `edited` | 編集 |
| `effect.get` | `layer`、`effect` | `effects` | 読む |
| `effect.add` | `layer`、`target`（content・mask）、`kind`、`values`、`channels`、`strength`、`enabled`、`index` | `edited` | 編集 |
| `effect.set` | `layer`、`effect`、`kind`、`values`、`channels`、`strength`、`enabled`、`index` | `edited` | 編集（全部で 1 段） |
| `effect.delete` | `layer`、`effect`、`confirm` | `edited` | 壊す |
| `effect.list_kinds` | なし | `kinds` | 読む |
| `history.info` | `set` | `history` | 読む |
| `undo` / `redo` | `set`、`steps`（1〜100） | `undone` | 編集の取り消し・やり直し |
| `preview` | `set`、`channel`、`max_edge`（1〜2048） | `preview` | 読む |
| `export.channels` | `set`、`channels`、`dir`、`name`、`confirm` | `exported` | 置き換え |
| `export.textures` | `set`、`template`、`dir`、`name`、`confirm` | `exported` | 置き換え |
| `export.psd` | `set`、`path`、`channel`、`mode`（bake・flat）、`confirm` | `exported` | 置き換え |
| `save` | `confirm` | `saved` | 壊す（開いている `.pgt` を上書き） |
| `save_as` | `path`、`confirm` | `saved` | 置き換え |

ツールの名前は、命令の名前の `.` を `_` にしたもの（`layer.set` → `layer_set`。`CommandSpec::tool_name`）です。
欄の型・範囲・説明は `pigmentra_ops::commands()`（命令の一覧。名前・日英の説明・読むだけか壊すか・引数と返事の JSON Schema）と、`command_schema()`・
`reply_schema()`・`error_schema()` で取れます。壊す印は `Danger`（`Always`・`WhenReplacing`）で、確認の欄（`confirm`）を持つ命令と持たない命令が、
この印と一致することを試験が確かめます。

## 取り消し

編集の命令は `Document::batch` の 1 回で、断られたら積んだ段を戻して文書を元のままにします。取り消しはセッションの中だけです（ファイルには残りません）。
同じ値を渡した編集は何も変えず（`edited.unchanged`）、取り消しの段を増やしません。

## 効果の種類と値

効果は `kind`（種類の名前）と `values`（欄の名前 → 数・真偽・選択肢の文字列）で足し、変えます。種類・欄の型・範囲・既定は `effect.list_kinds` が返し、
範囲の検査は文書（core）と同じ定義です（範囲の外は切り詰めず断ります）。渡さない欄は、足すときは既定、変えるときは今の値です。

- フィルター: `blur`・`sharpen`・`noise`・`levels`・`invert`・`normalize`・`color_balance`・`brightness_contrast`・`threshold`・`posterize`
  （調整レイヤーには `levels`・`invert`・`hue_saturation` などを `layer.add`・`layer.set` の `adjustment` で）。
- Generator: `edge_wear`・`dirt`・`position_gradient`・`thickness`・`direction`・`procedural_noise`・`grunge`。
- リスト・曲線・参照を持つ種類（`gradient_map`・`tone_curve`・`shape_gradient`・`id_color`・`anchor`）は、値だけでは足せません（`addable: false`）。
  すでにある段は `effect.get` で読め、強さ・有効・チャンネルは変えられ、値を渡して変えるのは断ります（その部分を黙って作り直しません）。
- Rust 版だけの種類（`rust_only: true`: ノイズ・グランジ、グラデーションマップ・トーンカーブ・カラーバランス・明るさ/コントラスト・2 値化・ポスタリゼーション）を使ったセットは、新しい文書の版で保存され、
  Unity 版（0.2.0）のブリッジは開けません（理由を言って断り、中身は消えません）。保存の返事の `notes` がそのセットを知らせます。
- 効果の種類を変えるとき、適用中のチャンネルに使えない設定は、どのチャンネルかを言って断ります（`channels` で選び直します）。

**画面なしでは効かない効果**: 焼いたメッシュマップ・モデルを読む Generator（`needs_baked_maps: true`）は、画面なしのホストにマップもモデルも無いので、入力のまま通します。
設定は文書に残りますが、見本・書き出し・保存した合成の PNG には入りません（返事の `notes`・`inactive_effects` に出ます）。手続き型のノイズ・グランジは、位置のマップが
無ければ UV で評価するので効きます。塗りつぶしの画像はプロジェクトの画像を渡します。

## 見本の画像

`preview` は、セット・チャンネル・最大の辺から PNG（上の行が先）を返します。画素は文書の正本の合成（書き出しのチャンネルの画像と同じ）で、縮めるときは箱の平均
（不透明度で重み付けた色の平均なので、透明の縁が黒くにじみません）です。拡大はせず、縮めない大きさでは合成の画素そのままです。

## 書き出し

書くのは検証済みの一時ファイルから 1 枚ずつの置き換えで、途中で失敗してももうあるファイルは変わりません。もうあるファイルは `confirm: true` が無ければ置き換えません
（書く前に、置き換えるファイルの一覧つきで断ります）。

- `export.channels`: チャンネルごとの PNG。名前は `<名前>_<チャンネル>.png`（セットが複数のとき `<名前>_<セット>_<チャンネル>.png`）。既定の名前は `.pgt` の名前。
- `export.textures`: テンプレート（`unity-standard`・`unity-hdrp`・`liltoon`）の画像のうち、読むものがある画像だけ。塗り広げ（UV の外）と焼いた AO は、モデルから作るもので、
  画面なしでは渡せないので使いません。
- `export.psd`: 1 つのチャンネルを PSD に（`bake` は層を残して PSD に形の無いものを焼き、焼いた・丸めた・落としたものを `notes` に出す。`flat` は合成を 1 枚）。
  書いたあと読み戻して確かめます。

## 保存

`FileHost` の保存は pigmentra-io の安全な保存です: 検証した一時ファイルから 1 回の置き換えで確定し、開いたあとに外で書き換えられたファイルは上書きせず（`conflict`）、
前の版は隣の `<名前>-backups~/` に残します（消しません）。

- 編集したセットだけ文書から作り直し（合成の PNG も）、編集していないセット・読むだけのセット・選択範囲・見た目などの別のエントリは、開いたファイルのバイト列のまま写します。
- 何も編集していなければ書きません（`saved.written: false`）。
- 古い形式のファイルは形式 7 へ上げて書きます（`saved.upgraded_from`）。
- `save_as` は、新しいファイルには確認が要らず、もうあるファイルは有効な `.pgt` に限って `confirm: true` で置き換えます（前の版は退避へ）。名前は `.pgt` で終わる必要があります。
- core で扱えない中身があるセットは**読むだけ**です（`read_only`。`set.info` は大きさと理由だけ）。保存しても、そのセットのバイト列は変わりません。

## ファイルの道

絶対パスはそのまま使います。相対パスは作業のフォルダ（`PathPolicy`。既定は今のフォルダ）からで、`..` で作業のフォルダの外へ出るものは理由つきで断ります
（`path_refused`）。字面だけの検査で、シンボリックリンクは追いません。空・NUL を含む・ドライブだけの相対（`C:foo`）も断ります。

## 誤り

| `code` | 意味 |
|---|---|
| `invalid_request` | JSON が読めない・引数が足りない・知らない欄・型が違う |
| `unknown_command` | 知らない命令の名前（`data.commands` に一覧） |
| `unsupported_version` | 命令の版が合わない（`data.supported`） |
| `no_document` | 開いている文書が無い |
| `not_found` | セット・層・効果・チャンネル・効果の種類・テンプレートが無い |
| `ambiguous` | 名前が複数に当たる（`data.candidates`。層は `{id, kind}`・セットは `{id, name}`・チャンネルは `{index, name}` の並び） |
| `invalid_value` | 値が範囲の外・選択肢に無い・組み合わせが断られた |
| `read_only` | 読むだけのセット |
| `unsupported` | その層・チャンネル・種類にはできない、この版では扱わない |
| `confirm_required` | 壊す操作に `confirm: true` が無い（`data.files` などに対象） |
| `path_refused` | 道が使えない（作業のフォルダの外・名前の形・通常のファイルでない） |
| `budget` | 予算・上限を超える |
| `refused` | 文書が断った操作（ロック・結合の条件など） |
| `busy` | 今はできない（ストロークの途中など） |
| `conflict` | 保存先が外で変わっている・別の保存が進んでいる |
| `invalid_project` | `.pgt` が壊れている・読めない形 |
| `io` | ファイルの読み書きに失敗した |
| `cancelled` | 取り消した |
| `internal` | 想定していない失敗 |

どの誤りも日本語と英語の両方の文を持ちます（`message.ja`・`message.en`）。断った命令は何も変えません。

## 版

命令の版は `COMMAND_VERSION`（今は 1）です。引数の欄を足すだけなら上げず、古い命令が読めなくなる変え方をするときに上げます。版の違う命令は `unsupported_version` で断ります。
`.pgt` の形式は変えません（保存は今の形式 7 か、名前を付けて残した選択範囲を使うファイルの 8 のまま）。

## 起動中のアプリへの通信の枠

`link` は、要求（`{"v":1,"id":7,"command":"layer.set","args":{...}}`）と返事（`{"v":1,"id":7,"ok":true,"reply":{...}}` か `{"v":1,"id":7,"ok":false,"error":{...}}`）の
JSON と、pigmentra-protocol の枠（`PGNK`、種類 `0x4f50` が要求、`0x4f51` が返事）への読み書きを持ちます。経路は pigmentra-protocol の手元の経路（Unix のソケット・Windows の
名前付きパイプ・鍵のファイルの確かめ合い）を、Live Link とは別の名前（`link::LINK_NAME` = `pigmentra-ops`）で使います。名前が違えば、ソケット・パイプも鍵のファイルも別です。
経路そのもの（待ち受け・つなぎ・鍵の確かめ合い）はこの crate には含みません。枠の中身の上限は 64 MiB で、超える返事は同じ `id` の `budget` の誤りに替えて返します。

起動中のアプリの受け口は、設定「外からの操作を受ける」が入っている間だけ、この名前で待ち受けます（環境変数 `PIGMENTRA_OPS_NAME` で名前を替えられます）。鍵のファイルは
`<名前>.key`（`pigmentra_protocol::auth::key_path`）で、挨拶は `pigmentra_protocol::link::connect_and_greet_as` です。挨拶のあとの枠は `ConnectionReader::raw()` で読み、書くのは
`Connection::send_frame` です。要求は画面のスレッドで 1 つずつ実行され、返事は要求の `id` で結びます（保存は裏で動くので、返事が保存の終わりまで遅れ、後の要求の返事より後になってよい）。
同時につなげるのは 8 つまで（9 つ目は挨拶で `Busy` の断りを受けます）。受け口が閉じるとき（設定を切ったとき・アプリが終わるとき）は、`Bye` の枠（Live Link と同じ種類）を送ってから
つながりを閉じます。切ったあとに残っていた要求は実行せず、返事も返しません（呼び手は `Bye` かつながりの切れで、受け口が閉じたと知ります）。相対パスはアプリが開いているプロジェクトの
フォルダからなので、呼び手は絶対パスにして渡してください。

`link::read_frame` は流れから枠を 1 つ読み、結果を 3 つに分けて返します。`Received::Frame`（枠がそろった）・`Received::Idle`（読みの時間切れ。つながりは続き、読みかけの分は
`FrameReader` に残るので、同じ `FrameReader` でもう一度呼ぶ）・`Received::Closed`（枠の切れ目で相手が閉じた）。枠の途中で閉じたとき（要求が欠けたとき）は `Closed` にせず、`io` の誤りにします。

## ホストを作る側へ

`OpHost` を実装すると、同じ命令が動きます。必要なのは、文書を開く（`open`）・セットの文書を読む（`read_set`）・書き換える（`write_set`）・保存する（`save`）です。書き出し（`export`）と
見本（`preview`）は、既定では `read_set` から `export::run`・`preview::render` を通します（起動中のアプリのホストは、アプリの書き出しの設定や合成の道へ向けて置き換えられます）。
`execute` は、壊す操作の確認 → 振り分けを行います。

## 試験

```sh
cargo test -p pigmentra-ops
cargo clippy -p pigmentra-ops --all-targets -- -D warnings
```

## この版で扱わないこと

描く（ストローク・塗りつぶし・選択）・ベイク・Live Link・モデルの読み込み・複数の文書を同時に開くこと。焼いたメッシュマップ・モデルを読む Generator の評価。
