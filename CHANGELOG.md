# Changelog

> Pigmentra is forked from [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter) (v0.4.0) and has merged its changes up to v0.7.0. Sections titled "YoluPainter x.y.z" below document the upstream YoluPainter history.

## 0.3.1

### English

- **Help menu answers in a window**: Check for Updates now always opens a window that shows "Checking…", then "Pigmentra is up to date" or why the check failed. Before, only a short line appeared in the status bar. About Pigmentra opens a window with the version.
- **Open Log Folder**: The folder now opens in front of Pigmentra instead of behind it.

### 正體中文

- **說明選單以視窗回應**：「檢查更新」現在一定會開啟視窗，先顯示「正在檢查更新…」，再顯示「已是最新版本」或檢查失敗的原因。以前只在狀態列短暫顯示一行。「關於 Pigmentra」會開啟顯示版本的視窗。
- **開啟記錄資料夾**：資料夾現在會開在 Pigmentra 前面，而不是後面。

### 日本語

- **ヘルプのメニューはウィンドウで答える**：「更新を確かめる」は、いつもウィンドウを開き、「更新を確かめています…」のあと「最新です」か確かめられなかった理由を出します。前は状態の帯に短く 1 行出るだけでした。「Pigmentra について」は版を出すウィンドウを開きます。
- **ログのフォルダを開く**：フォルダが Pigmentra の後ろではなく前に開きます。

## 0.3.0

### English

- **Update window**: When you check for updates from the Help menu and a newer version exists, a window shows the new and current versions and lets you update or choose Later. Opening About Pigmentra shows it again. The check at startup still only marks the Help menu.
- **Smaller source tree** (development only): Removed about 34 MB of reference data that no remaining test reads (it stays in the git history at tag 0.2.0), and CI builds only the test programs it runs.

### 正體中文

- **更新視窗**：從「說明」選單檢查更新且有新版本時，會出現視窗並列出新版本與目前版本，可選擇更新或「稍後」。開啟「關於 Pigmentra」時也會再次顯示。啟動時的檢查仍只在「說明」選單上加上標記。
- **縮小原始碼**（僅限開發）：移除約 34 MB 已無測試讀取的參考資料（仍保留在 git 歷史的 0.2.0 標籤中），CI 也只建置實際執行的測試程式。

### 日本語

- **更新のウィンドウ**：ヘルプのメニューから更新を確かめて新しい版があると、新しい版と今の版を並べたウィンドウが開き、更新するか「あとで」を選べます。「Pigmentra について」を開いたときもまた出ます。起動時の確かめは、これまでどおりヘルプのメニューに印を付けるだけです。
- **ソースの整理**（開発のみ）：もうどのテストも読まない 約 34 MB の正解のデータを消しました（タグ 0.2.0 の git の履歴に残ります）。CI は回すテストのプログラムだけをビルドします。

## 0.2.0

### English

- **Merged YoluPainter 0.5.0–0.7.0**: All upstream features and fixes up to YoluPainter 0.7.0 (see the YoluPainter sections below), renamed to Pigmentra's names and formats.
- **Traditional Chinese (Taiwan)**: The interface is available in 正體中文.
- **Leaner test suite** (development only): The tests are now 25 end-to-end tests that drive the app, the file formats and the release tools. The app itself is unchanged.

### 正體中文

- **合併 YoluPainter 0.5.0–0.7.0**：納入上游到 YoluPainter 0.7.0 為止的所有功能與修正（詳見下方 YoluPainter 各版本），並改用 Pigmentra 的名稱與格式。
- **台灣正體中文介面**：介面新增「正體中文」。
- **精簡測試**（僅限開發）：測試改為 25 個端對端測試，涵蓋應用程式、檔案格式與發布工具。應用程式本身沒有改變。

### 日本語

- **YoluPainter 0.5.0〜0.7.0 を取り込み**：YoluPainter 0.7.0 までの上流の機能と修正をすべて取り込み、Pigmentra の名前と形式にしました（下の YoluPainter の各版を参照）。
- **繁体字中国語（台湾）**：画面の言語に「正體中文」を追加しました。
- **テストの整理**（開発のみ）：テストを、アプリ・ファイル形式・配布の道具を動かす 25 本の端から端までのテストにしました。アプリそのものは変わりません。

## 0.1.0

### English

- **Initial Pigmentra release** (forked from YoluPainter v0.4.0, maintained by Puetsua).
- **Rebranding & independent formats**: Renamed application, binaries (`pigmentra`, `pigmentra-cli`), installer, Unity Live Link bridge (`pigmentra_bridge`), and project/asset formats (`.pgt`, `.pgsmart`, `.pgbrush`, `.pgsubtool`, `.pghide`, `.pgpose`, `.pggrad`, `.pgmaterial`, `.pcolors`).
- **Redesigned Pigmentra icon**: Brand-new sculptural pigment ribbon "P" icon across app, installer, and `.mcpb`.
- **Import `.ylp` projects**: Import legacy YoluPainter (`.ylp`) projects (formats 1–8, including layers, masks, selections, saved selections, mesh maps, shelf images, `.ylsmart`, and `.ylbrush`) directly via File → Import → YoluPainter Project (`.ylp`)…, File → Open…, or drag-and-drop without modifying the original `.ylp` file.
- **Multilingual READMEs**: English default `README.md`, Traditional Chinese (Taiwan) `README.zh-TW.md`, and Japanese `README.ja.md`.

### 正體中文

- **Pigmentra 首版釋出**（分支自 YoluPainter v0.4.0，由 Puetsua 維護開發）。
- **全面更名與獨立格式**：應用程式、執行檔（`pigmentra`、`pigmentra-cli`）、安裝程式、Unity Live Link Bridge（`pigmentra_bridge`）與專案／素材格式（`.pgt`、`.pgsmart`、`.pgbrush` 等）全面改名為 Pigmentra。
- **全新設計 Pigmentra 圖示**：重新設計流體色帶「P」造型應用程式與安裝程式圖示。
- **支援匯入 `.ylp` 專案**：可透過「匯入 → YoluPainter 專案 (.ylp)…」、「開啟…」或拖放檔案無損匯入舊版 YoluPainter `.ylp` 專案（格式 1–8，含圖層、遮色片、選取範圍、網格貼圖與素材庫），且不更動原始 `.ylp` 檔案。
- **多語系 README**：預設英文 `README.md`、台灣正體中文 `README.zh-TW.md` 與日文 `README.ja.md`。

### 日本語

- **Pigmentra 初回リリース**（YoluPainter v0.4.0 からフォーク、Puetsua により開発・保守）。
- **全面リブランドと独自形式**：アプリ名、実行ファイル（`pigmentra`・`pigmentra-cli`）、インストーラー、Unity Live Link ブリッジ（`pigmentra_bridge`）、プロジェクト・素材形式（`.pgt`・`.pgsmart`・`.pgbrush` 等）を Pigmentra へ一新。
- **Pigmentra アイコンの新規デザイン**：アプリ・インストーラー・`.mcpb` のロゴを刷新。
- **`.ylp` プロジェクトの取り込み**：従来の YoluPainter（`.ylp`）プロジェクト（形式 1〜8）を「ファイル → 読み込み → YoluPainter プロジェクト (.ylp)…」「開く…」またはドラッグ＆ドロップで元の `.ylp` を変更せずに取り込み可能。
- **多言語 README**：英語を既定の `README.md` とし、日本語（`README.ja.md`）・台湾繁体字中国語（`README.zh-TW.md`）を整備。

## YoluPainter 0.7.0

### 日本語

- **レイヤーセット**: 1 つのテクスチャセットの中に、名前の付いたレイヤーのまとまり（レイヤーセット）を複数持てるようにしました。「チャンネル」のパネルの行ごとのドロップダウンで、そのチャンネルの最終の結果（3D ビュー・書き出し・Live Link に出る物）を出すレイヤーセットか「なし」を選びます（「なし」はそのチャンネルの既定値）。レイヤーセットは「テクスチャセット」のパネルのセットの行の下・「レイヤー」のパネルの頭のドロップダウン・キャンバスの右上の欄で選び、作る・複製・名前の変更・並べ替え・削除・レイヤーを別のレイヤーセットへ移す、ができます。2D のキャンバス・ナビゲーター・スポイトは今のレイヤーセットの合成を見せ、出力に出していないレイヤーセットにも描けます。消したレイヤーセットから出していたチャンネルは「なし」になります。ユーザーチャンネルを足すと、同じ名前のレイヤーセットができます。PSD へは、レイヤーセットが 2 つ以上のとき、レイヤーセットごとのグループにして書き出します（1 つのときは今までどおり）。
- **1 つのテクスチャセットに複数のマテリアル**: 新規プロジェクトとプロジェクト設定を、テクスチャセットの行（名前・大きさ・マテリアル）に作り直し、1 つの行に複数のマテリアルを選べるようにしました。そのマテリアルの面は全部、同じテクスチャに描きます（ストローク・塗りつぶし・範囲・スポイト・ベイク・書き出しのパディング）。新規プロジェクトの「解像度」の欄は、行ごとの大きさに替わりました。Live Link の書き出しは、同じ PNG をマテリアルごとに Unity へ返します。
- **キャンバスの右上**: 2D のキャンバスの右上に 2 つのボタンを置きました。「目・UV・▽」は UV ワイヤーフレームの表示の切り替えと色・不透明度、描くチャンネルのボタンは、テクスチャセット・レイヤーセット・チャンネルの 3 列の欄を開き、選ぶ・追加するができます。
- **3D ビューを増やす**: 3D ビューのタブの並びの右の「＋」で、3D ビューを足せます（最初のビューを含めて 8 つまで）。ビューごとにカメラと表示の種類を持ち、表示の種類は各ビューの左上のドロップダウンで選びます（右上のアイコンから移しました）。「チャンネルだけ」でユーザーチャンネルを、「メッシュマップだけ」でほかのテクスチャセットのメッシュマップも見られます。保存するのはビューの並びだけです。
- **ハイドのモード**: ペイント・編集・ポーズに並ぶ 4 つ目のモードを追加しました。3D ビューごとに、UV アイランドを押すか四角で囲んで選び、`H` で隠し、`Alt+H` で全部出します。各ビューの右の引き出しでボーンで隠す・プリセット・ハイドの設定を、左下のシェルフでそのビューの隠し方の入り切りと、ハイドとポーズのプリセットを選べます。隠した面は、そのビューの描く・範囲・スポイト・パスの描き直しでも飛ばします。ポーズのパネルの「面を隠す」は、今のビューの隠し方になりました。
- **3D のブラシのアライメント**: 3D ビューの塗り方に「アライメント」を追加しました。「カメラ」（既定。今までの、画面の形をカメラから写す塗り方）と、「Tangent | Wrap」（ブラシの形を面に沿った距離で読み、角や曲面の向こうへ回り込む）から選びます。3D の塗り方の欄は、ブラシの詳細の「ストローク」の区分にあります（アプリ全体の設定です）。
- **スナップ回転**: 3D ビューのスナップ回転を `Alt`＋右ドラッグにし、ドラッグした向きへ 90° 隣の軸の視点（正面・背面・右・左・上・下）に切り替える形にしました（1 回のドラッグで 1 回だけ）。`Alt`＋左ドラッグは、3D ビューでは何もしません。ショートカットを変えていた割り当ては、そのままです。
- **ブラシの詳細**: ブラシサイズ・インク・色の変化・アンチエイリアス・ブラシ形状・ストローク・2-ブラシ形状・水彩境界・消去・補正・入り抜き・はみ出し防止の区分と、行の表に作り直しました。各行の左の目で、その行をツールプロパティにも出せます（ブラシごとに保存）。影響元のボタンで開く小さなウィンドウで、筆圧・傾き・速度・ランダムの使う・最小値（傾きは最大値も）・曲線を項目ごとに決めます。「画面上のサイズで指定」と、今のブラシのまま消す「消すモード」を追加しました。「ブラシの詳細」のボタンは、ツールプロパティの下の端の帯へ移しました。
- **ブラシのエンジン**: 色の変化（先端とストロークごとの色相・彩度・明度・サブ描画色混合率、変化対象）、散布効果、デュアルブラシの拡張（合成モード 13 種・サイズの連動・濃度・影響元・向き・2 つ目の複数の筆先と紙質と散布効果）、複数の筆先の繰り返し方法（折り返し・繰り返さない・一巡のみ・ランダムに一巡）と反転のしかた・先端同士の比較暗、紙質の回転、入り抜きの影響先（項目ごとの最小値）、色の混ぜの拡張（方式「重ねる」・知覚的な混色・輝度の補正・にじむ強さ・初めの絵の具の量）、補正（速度による手ぶれ補正・はらい・後補正）、水彩境界、参照レイヤーの線をはみ出さない「はみ出し防止」、連続吹き付け、リボン、最低 1 ピクセルを追加しました。2D と 3D の両方に効き、使わないブラシの線とファイルは前と同じバイトです。
- **CLIP STUDIO のブラシの取り込み**: 上の項目を `.sut` から写すようにしました。間隔の種類・手ぶれ補正・厚さの向き・筆先の向きの影響元・質感の合わせ方の読み違いを直しました。下地混色の値は、方式ごとの式で換算して写します。同じ `.sut` を取り込み直すと、ブラシの値が前と変わります（保存済みのブラシは変わりません）。
- **入り抜きのあるブラシ**: クリックの点と `Shift` の直線を、入り抜きで細らせずに全径で置くようにしました。
- **マスク**: マスクのサムネイルを別のレイヤーの行へドラッグして移動（`Alt` でコピー）、レイヤーのメニューの「マスクをコピー」「マスクに貼り付け」、白・黒のマスクの追加ができるようにしました。マスクに描いている間の `Ctrl+V` は、クリップボードの画像をマスクへ貼ります。
- **レイヤーのパネル**: 操作の帯を合成モードと不透明度のすぐ下へ移し、クリッピング・新規レイヤー・新規塗りつぶしレイヤー・グループ・新規調整レイヤー・削除の 6 つにしました（フィルター・ジェネレーター・マスク・上へ・下へは右クリックのメニュー）。クリッピングしたレイヤーは、字下げせずサムネイルの左の細い帯で示します。
- **新しい文書の初めのレイヤー**: 起動・新規プロジェクト・テクスチャセットとレイヤーセットの追加は、一番下に白の単色（「塗りつぶし 1」。Color だけ）、その上に空の「レイヤー 1」を選んだ形で始まります。そのまま書き出した Color の PNG は、白で不透明です。メニューの「単色」は、選んでいるレイヤーのすぐ下に作ります。Live Link の元の絵を入れるセットには、白の単色を置きません。
- **ファイルのドロップ**: ウィンドウに落とした PSD と画像（PNG・JPEG・TGA）は、「ファイルの取り込み」のウィンドウで、行ごとに入れ先（アセットだけ・テクスチャセットの新しいレイヤーセット・既存のレイヤーセットの一番上）を選んで取り込むようにしました。落とした PSD をそのまま新しいテクスチャセットにすることは無くなりました（メニューの「PSD を新しいテクスチャセットに…」は残っています）。
- **配布用に保存**: 写しに含める物を、種類ごとの区分と、アセットを 1 つずつ選ぶ形にしました。既定は前と同じ結果（使っているアセットを含め、使っていない物を含めない）です。
- **書き出し**: 「ファイル」に「前と同じ設定で書き出す」を追加しました。このプロジェクトで最後に書き出した設定で、ウィンドウを開かずに書き出します。
- **画面と操作**: `Tab` でメニューバーとビューだけを残して UI を隠せます。数のスライダーは、押した位置へ飛ばず、横に動かした量で値を変えます（`Shift` で 10 分の 1。動かさずに離すと押した位置の値。レイヤーの不透明度は今までどおり）。一覧の上で右ボタンを押したまま動かすとスクロールし、ツールバーの上ではポインタが通ったツールを選びます。操作の知らせは、下の帯の左端に 1 行で出ます。ブラシサイズの段を 28 に増やし、選んでいる段まで自動でスクロールします。プロパティのパネルは「レイヤー」のタブから始まり、スポイトは全レイヤーを対象にして始まります。
- **ファイルのメニュー**: 「最近開いたプロジェクト」（10 件まで）を追加しました。保存していない変更の問いを、アプリの中の「変更を確認」（既定）・「変更を破棄」・「キャンセル」の 3 つのボタンにしました。
- **PSD**: 取り込みで、名前が長すぎるレイヤーは名前を切り詰めて取り込み、2048 枚を超えるレイヤーの PSD は保存できる上限として断ります。キャンバスよりずっと大きなレイヤーは、キャンバスの中の画素だけを持って取り込みます（512² のキャンバスに、一様な色を RLE で圧縮した 20000² のレイヤーを取り込むとき、最大のメモリが 1668 MiB から 81 MiB。レイヤーのマスクのチャンネルは、はみ出していても今までどおり全体を持ちます）。書き出しで、点のグラデーションの塗りつぶしは画素に焼いて知らせ、出力の割り当てが「なし」のチャンネルは既定値の塗りつぶしレイヤーで最終の結果に合わせます。
- **合成**: 通過のグループのすぐ上に見えないレイヤーだけがクリッピングされているときも、Photoshop と同じくグループを分離して合成するようにしました（Anchor の読みも同じ）。そのような文書は見た目が変わります。
- **速さ**: 画素を直接書いたときに効果のキャッシュを全部捨てないようにし、方向のぼかしとモルフォロジーを速くしました（release のビルド・AMD Ryzen 9 7950X3D・256² の 1 ブロック・1 スレッドで、方向のぼかし（距離 256）が約 800 ミリ秒から約 255 ミリ秒、モルフォロジー（半径 64）が約 31 ミリ秒から約 10 ミリ秒。出力のバイトは同じ）。
- **Windows**: D3D12 のシェーダーのコンパイラーを、実行ファイルに組み込んだ DXC にしました（使えないときは FXC に戻ります）。Windows Ink で、ほかのマウスのボタンを押しながらペンを動かしたときに、視点が戻らない・パンがずれないようにしました（実機のペンとほかのデバイスの組み合わせでは確かめていません）。また、Windows と macOS で PNG をブラシの一覧・ライブラリ・ステンシルの画像の箱に落としても取り込まれなかった不具合を直しました。
- **そのほかの直し**: 保存していない変更の印を、文書の中身が保存した所と違うかで決めるようにしました（取り消したストロークや、Undo で保存した所へ戻ったときは消えます）。保存していない変更の問いが開いている間は、キー・別ウィンドウのキャンバスと 3D ビューとパネル・外からの操作で文書が変わらないようにしました。ヒストリーの行で移るとき、3D の確定待ちの線と打っている文字を先に確定します。3D で点のグラデーションの点を掴んだままウィンドウの外で離しても、ドラッグが終わります。許容差 0 の結合が、クリッピングの下地が替わって見た目の変わる結合を通していたのと、画素を変えないストロークが空の面を残していたのを直しました。3D の最低 1 ピクセルを、当たった面のテクセルの大きさで守ります。
- **互換**: 1 つのテクスチャセットに 2 つ以上のマテリアルを割り当てたプロジェクトは、`.ylp` の中身の形式 9 で保存し、0.6.x までのスタンドアロンは理由を出して開きません。レイヤーセットを 2 つ以上持つ文書と、出力の割り当てが「なし」のチャンネルを持つ文書は、正本のバージョン 36 で保存し、0.6.x までのスタンドアロンはバージョンの数で断ります。どちらも使わないプロジェクトは、今までと同じ形で書きます。新しいブラシの項目を使うブラシは `.ylbrush` のバージョン 6〜9 で保存し（使わないブラシは前と同じバイト）、前のバージョンのアプリは理由を出して読み飛ばします。3D ビューを足した画面の並びのファイルは、前のバージョンでは既定の並びで始まります。
- Unity のブリッジも 0.7.0 です（Live Link の受け渡しの形は変わっていません。複数のマテリアルを持つセットは、マテリアルごとに同じ PNG を返します）。

### English

- **Layer sets**: a texture set can now hold several named groups of layers (layer sets). The dropdown in each row of the Channels panel chooses the layer set whose composite is that channel's final result (what the 3D view, exports and Live Link show), or None (the channel's default value). Choose a layer set below its texture set's row in the Texture Sets panel, in the dropdown at the top of the Layers panel, or in the panel in the top right of the canvas; you can create, duplicate, rename, reorder and delete layer sets and move layers to another layer set. The 2D canvas, the Navigator and the eyedropper show the composite of the current layer set, and you can paint in a layer set that is not in the output. Channels output from a deleted layer set become None. Adding a user channel creates a layer set of the same name. In PSD exports, each layer set becomes its own group when there are two or more (with one, the export is the same as before).
- **Several materials on one texture set**: New Project and Project Configuration were rebuilt around texture set rows (name, size, materials), and a row can take several materials. All faces of those materials paint onto the same texture (strokes, fills, ranges, the eyedropper, baking and export padding). The Resolution field of New Project was replaced by the per-row size. Live Link exports send the same PNG back to Unity for each material.
- **Top right of the canvas**: two buttons now float in the top right of the 2D canvas. "eye · UV · ▽" turns the UV wireframe on and off and sets its color and opacity; the paint channel button opens a panel with three columns (texture sets, layer sets and channels) to choose and add them.
- **More 3D views**: the "+" to the right of the 3D view tabs adds 3D views (up to 8, counting the first one). Each view has its own camera and shading, and the shading is chosen in the dropdown in the top left of each view (moved from the icons in the top right). Channel Only can show user channels, and Mesh Map Only shows the mesh maps of the other texture sets too. Only the arrangement of the views is saved.
- **Hide mode**: a fourth mode next to Paint, Edit and Pose. In each 3D view, click or box-select UV islands, hide them with `H` and show all with `Alt+H`. The drawer on the right of each view has hiding by bone, presets and the hide settings, and the shelf in the bottom left turns that view's hiding on and off and chooses hide and pose presets. Hidden faces are also skipped by painting, ranges, the eyedropper and path redraws in that view. "Hide Surfaces" in the Pose panel now acts on the current view.
- **3D brush alignment**: painting in the 3D view gained an "Alignment": "Camera" (the default; the projection from the camera used so far) or "Tangent | Wrap" (reads the brush shape by distance along the surface, so it wraps over edges and curves). The 3D painting fields are in the Stroke category of Brush Details (they are app-wide settings).
- **Snap orbit**: the 3D view's snap orbit is now `Alt`+right-drag, and it switches to the axis view (front, back, right, left, top, bottom) 90° away in the direction you drag (once per drag). `Alt`+left-drag does nothing in the 3D view. Shortcuts you changed stay as you set them.
- **Brush Details**: rebuilt as a table of rows in the categories Brush size, Ink, Color change, Anti-aliasing, Brush shape, Stroke, 2nd brush shape, Watercolor edge, Erase, Stabilization, Taper and Do not cross lines. The eye at the left of each row also shows it in Tool Properties (saved per brush). The dynamics button opens a small window to set, per item, whether pressure, tilt, speed and random are used, with their minimum (and maximum for tilt) and curve. Added Specify by size on screen, and Erase Mode, which erases with the current brush. The Brush Details button moved to the strip at the bottom of Tool Properties.
- **Brush engine**: added color change (hue, saturation, value and sub color mix per tip and per stroke, and the change target), spray, dual brush extensions (13 blend modes, size link, density, dynamics, direction, and multiple tips, paper and spray for the second tip), repeat methods for multiple tips (ping-pong, hold, once, shuffle once) with flip rules and darken between tips, paper rotation, taper targets (with a minimum per item), color mixing extensions (the Layer method, perceptual mixing, luminance correction, blur strength and starting paint amount), stabilization (stabilize by speed, sweep and post correction), watercolor edge, "Do not cross lines" of reference layers, continuous spraying, ribbon, and at least 1 pixel. They work in 2D and 3D, and brushes that do not use them draw the same bytes and keep the same files.
- **CLIP STUDIO brush import**: the items above are now read from `.sut`. Fixed misreading of the spacing type, stabilizer, thickness direction, tip direction dynamics and texture blend. Color mixing values are converted with a formula per method. Importing the same `.sut` again gives different brush values from before (saved brushes do not change).
- **Brushes with taper**: a click and a `Shift` straight line are now placed at full size instead of being thinned by the taper.
- **Masks**: drag a mask thumbnail onto another layer's row to move it (`Alt` copies), use Copy Mask and Paste to Mask in the layer menu, and add a white or a black mask. While you paint on a mask, `Ctrl+V` pastes the clipboard image into the mask.
- **Layers panel**: the action strip moved right below the blend mode and opacity, with six buttons: Clipping, New Layer, New Fill Layer, Group, New Adjustment Layer and Delete (filters, generators, masks and Move Up/Down are in the right-click menu). A clipped layer is marked with a thin strip left of its thumbnail instead of an indent.
- **First layers of a new document**: startup, New Project and adding a texture set or a layer set start with a white solid fill ("Fill 1", Color only) at the bottom and an empty "Layer 1" above it, selected. A Color PNG exported as it is comes out opaque white. Solid Color from the menu is made right below the selected layer. Sets that receive Live Link originals get no white fill.
- **Dropping files**: PSDs and images (PNG, JPEG, TGA) dropped onto the window now go to the "Import Files" window, where you choose a destination for each row (assets only, a new layer set of a texture set, or the top of an existing layer set). A dropped PSD no longer becomes a new texture set by itself (the menu item "PSD as a New Texture Set…" remains).
- **Save for Distribution**: what goes into the copy is now chosen by category, with each asset selectable one by one. The default gives the same result as before (used assets in, unused ones out).
- **Export**: File gained "Export with Previous Settings", which exports with the settings of the last export in this project without opening the window.
- **Screen and controls**: `Tab` hides the UI except the menu bar and the views. Number sliders no longer jump to where you press; they change by how far you move sideways (`Shift` for a tenth; releasing without moving sets the pressed position; layer opacity works as before). Holding the right button and moving over a list scrolls it, and over the toolbar selects the tools the pointer passes. Notices appear on one line at the left end of the status bar. The Brush Size panel has 28 steps and scrolls to the selected one. The Properties panel starts on the Layer tab, and the eyedropper starts sampling all layers.
- **File menu**: added Open Recent (up to 10). The unsaved-changes question is now an in-app window with three buttons: Review Changes (the default), Discard Changes and Cancel.
- **PSD**: on import, a layer with a too-long name is imported with the name cut short, and a PSD with more than 2048 layers is refused at the limit a `.ylp` can save. A layer much larger than the canvas is imported holding only the pixels inside the canvas (importing a 20000² layer of one uniform color stored with RLE on a 512² canvas went from 1668 MiB to 81 MiB of peak memory; the channel of a layer mask is still held in full even when it extends past the canvas). On export, fill layers with point gradients are baked into pixels with a notice, and channels whose output is None get a default-value fill layer so the PSD matches the final result.
- **Compositing**: a pass-through group with only invisible layers clipped right above it is now isolated as in Photoshop (Anchors read it the same way). Such documents look different.
- **Speed**: writing pixels directly no longer drops the whole effect cache, and directional blur and morphology are faster (release build, AMD Ryzen 9 7950X3D, one 256² block on one thread: directional blur at distance 256 from about 800 ms to about 255 ms, morphology at radius 64 from about 31 ms to about 10 ms; the output bytes are the same).
- **Windows**: the D3D12 shader compiler is now DXC built into the executable (it falls back to FXC when DXC cannot be used). Under Windows Ink, when you move the pen with another mouse button held, the view is now kept from jumping back and the pan from drifting (not checked with real pens combined with other devices). Also fixed PNG files dropped onto the brush list, the library or the stencil image box not being imported on Windows and macOS.
- **Other fixes**: the unsaved-changes mark now follows whether the document differs from what was saved (it clears after a cancelled stroke or when undo returns to the saved state). While the unsaved-changes question is open, keys, the canvas, 3D view and panels in separate windows, and external operations no longer change the document. Jumping to a History row first commits a 3D stroke still being painted and the text being typed. Releasing a point gradient point outside the window in 3D now ends the drag. Fixed merges with a tolerance of 0 that changed the look by changing a clipping base, and strokes that changed no pixels leaving an empty surface. At least 1 pixel in 3D is now kept at the texel size of the face under the brush.
- **Compatibility**: a project with a texture set assigned to two or more materials is saved with content format 9 of the `.ylp`, and the standalone app up to 0.6.x refuses it with a reason. A document with two or more layer sets, or with a channel whose output is None, is saved with document version 36, which the standalone app up to 0.6.x refuses by the version number. Projects that use neither are written in the same form as before. Brushes using the new brush items are saved as `.ylbrush` versions 6 to 9 (other brushes keep the same bytes), and earlier versions of the app skip them with a reason. A layout file with added 3D views starts with the default layout in earlier versions.
- The Unity bridge is 0.7.0 too (the Live Link exchange has not changed; a set that holds several materials gets the same PNG back for each material).

## YoluPainter 0.6.1

### 日本語

- 新しい定規の「表示の範囲」のはじめを「選んでいるときだけ」に。
- 「重なった UV」の表示のはじめを切に。
- Linux 版（x86_64。ARM は試作）を配布。
- 塗りつぶしレイヤーのパスの取り消しで落ちる不具合と、結合したレイヤーの保存の不具合を修正。

### English

- New rulers start with "Visible In" set to "Only While Selected".
- "Overlapping UVs" starts off.
- Linux builds (x86_64; ARM experimental).
- Fixed a crash when undoing a path on a fill layer, and a save issue with merged layers.

## YoluPainter 0.6.0

### 日本語

- **モード**: 描くのは「ペイント」のモードだけにして、「編集」「ポーズ」のモードを追加しました。オプションバーの左端のドロップダウン、`Ctrl+Tab` のパイメニュー、「表示 → モード」で替えます。編集のモードでは、3D ビューの印で塗りつぶしの投影の箱・デカール・グラデーションデカール・フィルターの形・点のグラデーションの点・3D のパス・3D の定規を選び、`G`（移動）・`R`（回転）・`S`（拡縮）か、ツールの帯の移動・回転・拡縮で動かせます。ポーズのモードでは、選んだボーンを同じ操作で動かします。この 2 つのモードでは、2D のキャンバスは見るだけです。
- **視点の操作**: 回す・動かす・寄る・色を取る操作を、2D と 3D でそろえました。右ボタンは、どのツールでもスポイトです（2D は押したまま動かすと見本の色が付いてきて、離した所の色を取ります。3D は動かさずに離したとき。3D の右ドラッグは回転です）。`Alt`＋左ドラッグは、2D が表示の回転（15° 刻み）、3D が軸に吸い付くスナップ回転です。3D では、右ボタンを押している間の `W`/`S`・`A`/`D`・`Q`/`E` で視点を前後・左右・下上へ動かせます（`Shift` で速く）。クローンの元は、2D でも 3D でも `Alt`＋クリック（動かさずに離す）で決めます。使えなくなった組み合わせ: 3D の `Shift`＋右ドラッグと `Alt`＋`Shift`＋左ドラッグ（移動）、2D の `R`＋左ドラッグと `Shift`＋中ボタンドラッグ（回転）、2D の `Alt`＋クリックの一時的なスポイト（右ボタンに替わりました）、3D の `Alt`＋左ドラッグの自由な回転。
- **正投影と軸の印**: 3D ビューの右上の軸の印（X・Y・Z の丸）を押すと、その軸の向きから見る視点になります。真ん中の丸で透視と正投影を切り替え、印のドラッグで回せます。軸の向きを選んだときと、`Alt`＋ドラッグで軸に吸い付いたときは正投影になり、回して軸から外れると透視へ戻ります（設定「軸の向きで正投影」。はじめは入）。視点のパイメニューにも、軸の向きの視点と正投影の切り替えがあります。
- **3D ビューに描く**: ブラシの設定が、2D と同じ式で 3D ビューにも効きます（画像の筆先・ゆらぎ・テクスチャ・デュアルブラシ・入り抜き・手ぶれ補正・色の混ぜ・ステンシルなど。ダブも 2D と同じく線の長さで間隔ごとに置きます）。グラデーション・図形・定規は、画面の上でドラッグして、見えている面へ写して描けます。クイックマスクと対称は 2D と 3D の両方で効き、3D も 1 回の操作のメモリを超えるときはストロークごと取り消します。3D でも `Shift` の直線・タッチの筆圧・近い色のバケツが使えます。
- **3D ビューで選ぶ**: 長方形選択・楕円形選択・なげなわ・多角形選択を、3D ビューの画面の上で引いて、見えている面のテクスチャの画素を選べます。自動選択・選択ペン・選択消しも 3D ビューで使えます。選択範囲の縁（クイックマスクのあいだは赤い重ね）は、見えている面の上にも出ます。
- **3D ビューの絵**: 斜めに見た面の絵がぼやけません（塗った絵の読み出しに 16 倍の異方性フィルタリング）。離れて見たときや斜めの面で、UV の継ぎ目に塗りつぶしの色の線が出る不具合を直しました。大きなブラシの 1 つのダブが数倍軽くなり（試験用のモデルでの測りで 2.6〜5.0 倍）、速く動かしても画面が固まりません。
- **ショートカットの設定**: キー・マウスの組み合わせ・パイメニューを、「編集 → 設定…」の「ショートカット」の表で変えられます。ぶつかりは行を赤くして知らせ、全部を書き出し・読み込みできます。変えた所は、設定のフォルダの `keymap.json` に残ります。ツールのキーは、押している間だけそのツールにして、離すと前のツールへ戻す動き方も選べます。
- **ブラシ**: アンチエイリアス（なし・弱・中・強）で、硬い筆や細い線の縁を画素の段にしません（ブラシの詳細の「形状」とパスのブラシ。2D と 3D の両方）。ブラシの一覧は、行の右クリックに「ブラシの設定…」と「グループへ移す」を追加し、ブラシを引いている間は落とせるグループのタブが光ります。
- **ペン**: Windows では、Windows Ink のほかに WinTab からも筆圧・傾き・消しゴムの端を読めます（「編集 → 設定…」の「ペン」の「ペンの入力」で選びます）。Mac では、Wacom などのタブレットの筆圧・傾き・消しゴムの端を読みます（試し。「ペン」の「タブレットの筆圧（試し）」）。
- **パネルと既定の並び**: 「ツールプロパティ」「ブラシサイズ」「マテリアル」を独立したパネルにしました。複数のチャンネルを塗る設定は、ツールプロパティの区分「塗るチャンネル」になり、選択のツールにも出ます。既定の並びは、3D ビューとキャンバスを左右に並べ、チャンネルとアセットを右上のテクスチャセットの組へ移し、ナビゲーターは閉じています。ナビゲーターとアクションは「ウィンドウ」のメニューで開閉します。並びを変えるまでは、ウィンドウの幅に合わせて右の列の幅が追いかけ、カラーの色相の円は欄いっぱいまで大きくなります。前の版が保存した並びでも、新しいパネルを追加して読みます。別ウィンドウから戻したパネルは、元の位置へ戻ります。選択のツールのツールプロパティは作成方法（新規・追加・削除、「⋯」で共通）の帯だけになり、全選択・解除・反転・クイックマスクの行と「選択範囲を変更」の欄は外しました（同じ操作は「選択範囲」のメニューと、選択範囲の下の帯にあります）。
- **設定のウィンドウ**: 言語・ショートカット・筆圧の調整・更新の設定を、メニューから「編集 → 設定…」へ集めました。左の区分（一般・ペン・ショートカット・表示・メモリ・処理・3D ビュー・ファイル・Live Link と外からの操作・更新）と、上の「設定を探す」欄で選べます。
- **書き出しとインポート**: 「ファイル → テクスチャを書き出す…」は、書き出すテクスチャセットを選び、出力テンプレート・パディングを決め、書き出すファイルの一覧を確かめて書き出す 1 つのウィンドウになりました。「ファイル」に「インポート」の入れ子のメニューを作り、PSD の取り込みは「PSD を新しいテクスチャセットに…」「PSD を今のテクスチャセットに…」にしました。
- **パスレイヤーとテキストの色**: 「レイヤー → 新規パスレイヤー」で、点の無いパスを持つレイヤーを作って、パスのツールへ替えられます。テキストのツールプロパティの「テキストの色」で、描画色（描画色を変えると、選んでいるテキストが同じ色になります）かツールの色かを選べます。
- **ファイル**: ファイルを選ぶウィンドウは、その種類で前に選んだフォルダか、プロジェクトのあるフォルダから始まります。退避（前の版）の `.ylp` は、保存先を持たないプロジェクトとして開き、モデルは元の `.ylp` のあるフォルダから探します。配布用に保存では、「素材の出どころのパス」を除く選び（はじめは全部を選んでいます）のとき、テキストレイヤーのフォントの場所をファイル名だけにして作った人のユーザー名などを残さず、「モデルの参照」を除くと Live Link で開いたモデルの記録も除きます。
- **速さ**: ARM（Apple Silicon の Mac など）の CPU で NEON を使います。画面の更新を垂直同期まで待たずに出して、描く線の遅れを縮めました（「編集 → 設定…」の「垂直同期」で戻せます。次の起動から効きます）。キャンバスの GPU の表示は、常駐させるタイルの上げを 1 回の転送にまとめました。
- **ベイク**: メッシュマップのベイクの光線のマップ（AO・厚み・ベントノーマル）を、RT コア（ハードウェアの光線追跡。Windows は Vulkan、macOS は Metal）のある GPU では既定で RT コアで焼きます。光線のマップ 3 種（試験用の 6.9 万面のモデル・2048²・光線 64 本）で、RTX 3050 Laptop（Vulkan）が約 7.5 倍、Apple M4（Metal）が約 5.7 倍速く、高ポリからの投影（別の試験用モデル。全 10 マップ）では約 2.4〜2.7 倍です。同じ光線を RT コアを使わない道と比べて合わないとき・使えない GPU では従来の道で焼きます。ドライバーが固まる PC のために、「編集 → 設定…」の「表示」に「ベイクで RT コアを使う」を追加しました。使った道と、使わなかった理由は、ベイクのウィンドウの最後のベイクの行に出ます。
- **そのほかの直し**: ジェネレーターを追加した直後に、焼いてあるマップなのに「効果がありません（マップがありません）」と出る不具合を直しました。開き直したプロジェクトのメッシュマップのセットが、モデルを読み終えると最新になります。Live Link で開いたプロジェクトを保存して開き直すと、ポーズの回転が最後の桁だけずれて、焼いたメッシュマップが古いと判定されることがある不具合を直しました（Apple Silicon の Mac で起きやすく、ほかの PC でも一部のポーズで起きました）。GPU のエラーで続けられないとき、失った GPU で描こうとして二重に落ちるのをやめ、理由を分かりやすい文で知らせます。合成に要る機能を持たない GPU では、キャンバスの GPU の表示を使えない理由を「GPU の機能が足りません」と出します。標準の大きさで画面の文字の下線・ダッシュ・マイナスが消える不具合を直しました。ツールチップは、動きを説明する文をやめ、名前とキーだけにしました。ロックのメニューの項目は「透明部分をロック」のように言い切り、レイヤーのメニューからは変形（「編集」のメニューにあります）を外しました。エフェクトの行の警告の印にポインタを置くと、行のツールチップと重ならず理由だけを出します。Windows で、帯をペンや指で引いてウィンドウを動かしたあとも、ペンとマウスで掴めます。
- **定規**: 定規をレイヤー（グループも）に付けて、プロジェクトと一緒に保存するようにしました。種類は直線定規・平行線・同心円・パース・**対称**です。対称は、線の本数（2〜16）と線対称・回転対称で決まる定規で、斜めの軸や 6 本以上にも写せます。どの描くレイヤーで見えて効くかは、定規ごとの「表示の範囲」（すべてのレイヤー・同じグループの中・選んでいるときだけ）と、付けたレイヤーの目で決まります。レイヤーの一覧に「定規」のアイコンが出て、押す・`Shift` ＋クリックで表示を全部入り切り・ドラッグで別のレイヤーへ移す・右クリックで表示と範囲と削除ができます。プロパティに「定規」の区分（行ごとの表示・印・削除と、種類ごとの値）を追加しました。結合で、定規が結果のレイヤーの上限（64 個）を超えるときは、理由を出して結合を断ります。
- **3D の定規**: 3D ビューでも定規のツールで、モデルの面を押して引くと、選んでいるレイヤーに 3D の定規（モデルの空間の値。プロジェクトと一緒に保存）を作ります。対称は、引いた線と視線で決めた面（`Shift` でモデルの軸へ）か、押して離しただけなら境界の中心を通る X の鏡です。3D ビューに、見えている 3D の定規（対称の面と軸・直線・平行線・同心円・パース）を重ね、効いていない特殊定規は薄く、選んでいる定規は橙で描きます。ブラシのストロークは、描き始めのカメラで画面に写した線（直線定規は a・b の線、平行線とパースは押した面の点から、同心円は a を通る軸のまわりの、押した面の点の高さの円）へ寄ります。編集のモードでは、3D の定規に印が出て、`G`・`R`・`S`・軸の固定・移動の矢印と回す輪・端の点の四角・`Alt+G`/`Alt+R`/`Alt+S`・`Delete`・`H` で動かせます。「スナップする特殊定規の切り替え」（`Ctrl+4`）は、ポインタが乗っているビューの空間を回します。どちらのビューにも乗っていなければ、最後にツールで描き始めたビューの空間を、それも無ければ、描ける先が 3D ビューだけのときは 3D、そうでなければ 2D の空間を回します。
- **スナップ**: 「定規にスナップ」（`Ctrl+1`、直線定規）と「特殊定規にスナップ」（`Ctrl+2`、平行線・同心円・パース・対称）に分けました。直線定規は、描き始めが定規から画面で 26 点以内のときだけ寄せます。特殊定規は、見えている中で印のある 1 つだけが効き（2D と 3D は別に 1 つずつ）、「スナップする特殊定規の切り替え」（`Ctrl+4`）で回せます。
- **対称**: ブラシの詳細・オプションバーの対称の欄と、アプリに 1 つの対称の設定を、対称定規に替えました。1 つのテクスチャセットの対称定規は、そのテクスチャセットに付きます。パスの対称は、入れるときに効いている対称定規の値を写し、斜め・6 本以上の線対称も写せます。
- **バケツと自動選択**: 2D のキャンバスで対称定規が効いているとき、ツールプロパティの「対称定規にスナップ」（初めは入）が入っていると、押した点の写しの全部の点から範囲を求めて、バケツは和を 1 回で塗り、自動選択は和を今の作成方法で 1 回の選択範囲にします（どちらも 1 回の取り消し）。3D ビューでは写しません。バケツのサブツールの設定に、この切り替えを含めました。
- **ツール**: 定規のツールのツールプロパティに、線の本数・線対称・角度の刻み・「編集レイヤーに作成」を追加しました。置いた定規は、つまみ（円・四角）で動かします。サブツールに「対称定規」と「回転対称」を追加しました。
- **空の 3D ビュー**: モデルが無いとき、3D ビューの主のボタンは「新規プロジェクト…」になりました（ファイルメニューの新規プロジェクトと同じ動きです）。「試しの立方体を読む」はその下の控えめなボタンに移しました。
- **互換**: 次のプロジェクトは、.ylp の中身の版（正本の版）が新しくなって保存され、0.5.x までのスタンドアロンと、0.4.x までの Unity 版（Unity のパッケージ）では開けません。パスのブラシのアンチエイリアスが「なし」でないパスのあるプロジェクト（新しく作るパスは今のブラシの段を取り、はじめは「中」なので、パスのあるプロジェクトはふつうこれに当たります。中身の版 34）と、定規を持つプロジェクトや、斜めの線対称・6 本以上の線対称のパスのあるプロジェクト（中身の版 35）です。使っていないプロジェクトは今までの版のままです（縦か横の向きの 2 本・4 本の線対称と回転対称のパスも前の版のまま）。なくなったこと: 同じ空間（2D か 3D）の中で、対称とパースなど特殊定規を同時に使うこと（2D と 3D は別に 1 つずつ数えるので、2D の対称と 3D の対称の同時は残ります）、テクスチャセットをまたぐ対称、軸の線だけを隠して対称で描くこと、オプションバーのボタン 1 つでの対称の入り切り（対称定規を置き、「特殊定規にスナップ」で入り切りします）、直線定規へどこから描き始めても寄ること（描き始めが近いときだけ寄せます）、ツールで種類を替えると置いてある定規も替わること（ツールの種類は、これから作る定規のものです）、3D ビューの画面に貼り付く定規（視点を回しても画面の同じ所に残る直線など。代わりに、モデルの空間の 3D の定規を使います）。バケツのサブツールのプリセットには「対称定規にスナップ」の欄が増え、0.6.0 が書いたそのファイルは 0.5.x では読み飛ばされます（ほかのツールのファイルは読みます）。欄の無い古いファイルは入として読みます。
- **Mac（試作）**: 署名のない `YoluPainter.app`（Apple Silicon 向けと Intel 向けの両方のコードを持つ universal。確かめたのは Apple Silicon の Mac での起動・設定とログの書き込み・署名・universal の形までで、ウィンドウの表示と描画は未確認）を入れた zip を、Release に付けました。Apple の署名と公証はなく、初めて開くときは、「システム設定 → プライバシーとセキュリティ → セキュリティ → 開く → このまま開く」で通します。アプリは自分では更新せず、新しい版があるとリリースのページを開く項目で知らせます（[ダウンロードと更新の「Mac（試作）」](docs/INSTALL.md#mac試作)）。
- Unity のブリッジも 0.6.0 です（Live Link の受け渡しの形は変わっていません）。

### English

- **Modes**: Painting now happens only in Paint mode, and Edit and Pose modes are new. Switch with the dropdown at the left end of the options bar, the `Ctrl+Tab` pie menu, or View → Mode. In Edit mode, the markers in the 3D view select fill projection boxes, decals, gradient decals, filter shapes, points of point gradients, 3D paths and 3D rulers, and `G` (move), `R` (rotate) and `S` (scale), or Move, Rotate and Scale on the toolbar, move them. In Pose mode the same operations move the selected bone. In these two modes the 2D canvas is for viewing only.
- **View controls**: Orbiting, panning, zooming and picking colors are now the same in 2D and 3D. The right button is the eyedropper from any tool (in 2D, press it and drag to move the sample color along and release to pick the color there; in 3D, release without moving; a right-drag in 3D still orbits). `Alt`+left-drag rotates the view in 2D (in 15° steps) and does a snapping rotation onto the axes in 3D. In 3D, `W`/`S`, `A`/`D` and `Q`/`E` while the right button is held move the view forward / back, left / right and down / up (`Shift` for faster). The clone source is set by `Alt`+click (release without moving) in both 2D and 3D. Combinations that no longer work: in 3D, `Shift`+right-drag and `Alt`+`Shift`+left-drag (pan); in 2D, `R`+left-drag and `Shift`+middle-drag (rotate) and the temporary eyedropper of `Alt`+click (now the right button); and the free rotation of `Alt`+left-drag in 3D.
- **Orthographic view and the axis widget**: Press a circle of the axis widget at the top right of the 3D view (X, Y and Z) to look along that axis. The center circle toggles between perspective and orthographic, and dragging the widget orbits. Choosing an axis view, or snapping onto an axis with `Alt`+drag, makes the view orthographic, and orbiting away from the axis brings back perspective (the setting "Orthographic on axis views" is on at first). The view pie menu also has the axis views and the orthographic toggle.
- **Painting in the 3D view**: Brush settings work in the 3D view with the same formulas as in 2D (image tips, scatter, texture, dual brush, taper, stabilizer, color mixing, stencil and more; dabs are placed at intervals of the line length, as in 2D). Gradient, Shape and Ruler are dragged on the screen and painted onto the visible faces. Quick Mask and symmetry work in both 2D and 3D, and in 3D too a stroke that does not fit in the memory of one operation is undone as a whole. `Shift` lines, touch pressure and the near-color Fill bucket also work in 3D.
- **Selecting in the 3D view**: Rectangle Select, Ellipse Select, Lasso and Polygon Select are dragged on the screen of the 3D view and select texture pixels of the visible faces. Magic Wand, Selection Pen and Selection Eraser also work in the 3D view. The outline of the selection (a red overlay during Quick Mask) is drawn on the visible faces too.
- **3D view image**: Faces seen at a grazing angle no longer blur (16× anisotropic filtering when reading the painted image). Fixed lines in the Fill color appearing on UV seams when seen from far away or on slanted faces. One dab of a large brush is several times lighter (2.6 to 5.0 times in measurements on a test model), and moving it fast no longer freezes the screen.
- **Keyboard shortcut settings**: Change keys, mouse combinations and pie menus in the Keyboard Shortcuts table of Edit → Settings…. Conflicts turn the row red, and everything can be exported and imported. Your changes are kept in `keymap.json` in the settings folder. Tool keys can also be set to switch to the tool only while held and return to the previous tool on release.
- **Brushes**: Anti-aliasing (None, Weak, Medium, Strong) keeps the edges of hard brushes and thin lines from stepping (in Shape of Brush Details and in the path brush, in both 2D and 3D). In the brush list, the context menu of a row gained Brush Settings… and Move to Group, and while you drag a brush the group tabs it can be dropped on light up.
- **Pen**: On Windows, pressure, tilt and the eraser end can also be read through WinTab instead of Windows Ink (choose under Pen input in the Pen category of Edit → Settings…). On Mac, pressure, tilt and the eraser end of tablets such as Wacom are read (experimental; Tablet pressure (experimental) in the Pen category).
- **Panels and the default layout**: Tool Properties, Brush Size and Material are now independent panels. The setting for painting several channels at once became the Paint Channels section of the tool properties, and it also shows for the selection tools. The default layout puts the 3D View and the Canvas side by side, moves Channels and Assets into the Texture Sets group at the top right, and keeps the Navigator closed. Open and close the Navigator and Actions from the Window menu. Until you rearrange the panels, the width of the right column follows the width of the window, and the hue wheel of Color grows to fill its field. A layout saved by an earlier version is still read, with the new panels added. A panel brought back from a separate window returns to its former place. The tool properties of the selection tools now hold only the strip of creation modes (New, Add, Subtract, and Intersect behind the ⋯ button); the rows for Select All, Deselect, Invert and Quick Mask and the Modify Selection section are gone (the same operations are in the Select menu and the bar below a selection).
- **Settings window**: Language, shortcuts, pressure adjustment and update settings moved from the menus into Edit → Settings…. Choose among the categories at the left (General, Pen, Keyboard Shortcuts, Display, Memory, Processing, 3D View, Files, Live Link & Commands, Updates) or with the Search Settings field at the top.
- **Export and import**: File → Export Textures… is now one window where you choose the texture sets to export, set the output template and padding, and check the list of files to be written. The File menu has a new Import submenu, and a PSD is imported with PSD as a New Texture Set… or PSD into the Current Texture Set….
- **Path layers and text color**: Layer → New Path Layer creates a layer holding a path without points and switches to the Path tool. The Text Color in the tool properties of the Text tool chooses between the paint color (changing the paint color gives the selected text the same color) and the tool's own color.
- **Files**: File dialogs start in the folder you last chose for that kind of file, or in the folder of the project. A backup (an earlier version) `.ylp` opens as a project without a save location, and its model is looked for in the folder of the original `.ylp`. When "Asset source paths" is removed (everything is selected at first), Save for Distribution keeps only the file name of a text layer's font so that the user name of whoever made it is not left in the copy, and removing "Model reference" also removes the record of a model opened through Live Link.
- **Speed**: ARM CPUs (such as Apple Silicon Macs) use NEON. The screen is now presented without waiting for the vertical sync, which shortens the delay of the line you draw (turn VSync back on in Edit → Settings…; it takes effect at the next start). The canvas GPU display sends the resident tiles in one transfer.
- **Baking**: Mesh-map baking now uses the RT cores (hardware ray tracing; Vulkan on Windows, Metal on macOS) by default for the maps that cast rays (AO, thickness and bent normal) on a GPU that has them. For the three ray maps (on a test model of 69,000 faces, 2048², 64 rays), it was about 7.5 times faster on an RTX 3050 Laptop (Vulkan) and about 5.7 times faster on an Apple M4 (Metal), and for projection from a high-poly model (a different test model, all 10 maps) about 2.4 to 2.7 times. When the answers do not agree with the path that does not use the RT cores, or the GPU does not have them, it bakes the previous way. For a PC whose driver hangs, Edit → Settings… → Display gained "Use RT cores for baking". The bake window's last-bake line shows the path used and why the RT cores were not used.
- **Other fixes**: Fixed "The effect has no effect (no map)" appearing right after adding a generator even though the map was baked. A reopened project's mesh map sets become up to date once the model has loaded. Fixed baked mesh maps being judged outdated after saving and reopening a project opened through Live Link, because the pose rotations came back off in the last digit (more often on Apple Silicon Macs, and for some poses on other PCs). When a GPU error prevents the app from continuing, it no longer tries to draw with the lost GPU and crash a second time, and it explains the reason in a clearer sentence. On a GPU that lacks the features compositing needs, the canvas GPU display now says "The GPU lacks the needed features" as the reason it cannot be used. Fixed underscores, dashes and minus signs disappearing from the UI text at the standard size. Tooltips no longer describe behavior and hold only the name and the key. The lock items of the menu say what they do, such as Lock Transparent Pixels, and the Layer menu no longer holds the transforms (they are in the Edit menu). Pointing at the warning mark of an effect row now shows only the reason, without the row's tooltip on top of it. On Windows, the pen and the mouse can grab the bars again after a bar dragged with the pen or a finger has moved the window.
- **Rulers**: Rulers now belong to a layer (a group too) and are saved with the project. The kinds are Straight Ruler, Parallel, Concentric, Perspective and **Symmetry**. A symmetry ruler is decided by its number of lines (2 to 16) and line or rotational symmetry, and it can copy across diagonal axes and 6 or more lines. Where a ruler is seen and takes effect depends on its Visible In setting (All Layers, Within the Same Group, Only While Selected) and the eye of the layer it is on. The layer list shows a Ruler icon: click it, `Shift`+click to show or hide all, drag it onto another layer to move the rulers, or right-click for Show, Visible In and Delete. Properties gained a Ruler section (per-row eye, mark and delete, and the values for each kind). A merge whose result would hold more rulers than the limit of 64 on one layer is refused with the reason.
- **3D rulers**: in the 3D view too, the Ruler tool creates a 3D ruler (a value in model space, saved with the project) on the selected layer when you press on a face of the model and drag. A symmetry ruler is the plane of the line you drew and the line of sight (`Shift` turns it to a model axis), or, if you only press and release, an X mirror through the center of the bounds. The 3D rulers you can see (symmetry planes and axes, straight, parallel, concentric and perspective) are drawn over the 3D view, with special rulers that are not in effect faint and the selected ruler orange. Brush strokes are pulled onto lines projected to the screen with the camera at the start of the stroke (the line through a and b for a straight ruler, a line from the pressed point on the face for parallel and perspective, and the circle around the axis through a, at the height of the pressed point, for concentric). In Edit mode, 3D rulers show a marker and move with `G`, `R`, `S`, axis locks, the move arrows and rotation rings, the end-point squares, `Alt+G`/`Alt+R`/`Alt+S`, `Delete` and `H`. Switch the Snapping Special Ruler (`Ctrl+4`) cycles the special rulers of the space of the view the pointer is over. If it is over neither view, it uses the view where you last started drawing with a tool, and if there is none, 3D when you can only paint in the 3D view and 2D otherwise.
- **Snap**: split into Snap to Ruler (`Ctrl+1`, straight rulers) and Snap to Special Ruler (`Ctrl+2`, Parallel, Concentric, Perspective and Symmetry). A straight ruler pulls only when the stroke starts within 26 points on the screen of the ruler. Of the special rulers you can see, only the one with the mark takes effect (one for 2D and one for 3D, counted separately), and Switch the Snapping Special Ruler (`Ctrl+4`) cycles through them.
- **Symmetry**: the Symmetry category of Brush Details, the symmetry control on the options bar and the app-wide symmetry setting are replaced by symmetry rulers. A texture set's symmetry rulers belong to that texture set. A path's symmetry copies the values of the symmetry ruler in effect when you turn it on, and can copy diagonal and 6-or-more-line symmetry too.
- **Fill and Magic Wand**: on the 2D Canvas, when a symmetry ruler is in effect and Snap to Symmetry Ruler in the tool properties is on (it is on at first), they work out the extent from every copy of the pressed point: Fill fills the union at once, and Magic Wand combines the union with the selection by the current creation mode as one selection (one undo step each). The 3D View does not use the copies. The Fill sub tool settings include this switch.
- **Tools**: the Ruler tool's tool properties gained Lines, Line Symmetry, Angle Step and Create on Edit Layer. Move a placed ruler by its handles (circles and squares). Sub tools gained Symmetry Ruler and Rotational Symmetry.
- **Empty 3D view**: when there is no model, the main button of the 3D view is now "New Project…" (the same as New Project in the File menu), and "Load Test Cube" is a quieter button below it.
- **Compatibility**: a project with paths whose brush anti-aliasing is not "None" (a new path takes the anti-aliasing of the current brush, which is Medium at first, so a project with paths usually falls here; content version 34 of the .ylp), and a project with rulers or with paths that use a diagonal line symmetry or a line symmetry of 6 or more lines (content version 35), is saved with a newer content version (the canonical version) of the .ylp that the standalone app up to 0.5.x and the Unity version (the Unity package) up to 0.4.x cannot open. Projects that use none of these keep their version (paths with a 2- or 4-line symmetry along the vertical or horizontal direction, and rotational symmetry, keep it too). What is gone: using two special rulers, such as symmetry and perspective, together in one space (2D or 3D; the two spaces are counted separately, so a 2D and a 3D symmetry can still be used together), symmetry across texture sets, painting with symmetry while only its axis lines are hidden, turning symmetry on and off with one button on the options bar (place a symmetry ruler and turn it on and off with Snap to Special Ruler), a straight ruler pulling a stroke that starts anywhere (it pulls only when the stroke starts near it), changing the kind in the tool also changing the rulers already placed (the kind in the tool is for the rulers you create next), and the ruler that stuck to the screen of the 3D view (a straight line that stayed at the same place on the screen when you orbited; use a 3D ruler in model space instead). The Fill sub tool presets gained a Snap to Symmetry Ruler field, so 0.5.x skips that file when 0.6.0 wrote it (it still reads the files of other tools). A file without the field is read as on.
- **Mac (experimental)**: the Release now has a zip with an unsigned universal `YoluPainter.app` (code for both Apple Silicon and Intel; on an Apple Silicon Mac, only launching, writing settings and logs, the signature and the universal structure were checked; the window display and drawing were not). It has no Apple signature or notarization; the first time, open it with System Settings → Privacy & Security → Security → Open → Open Anyway. The app does not update itself; when a new version exists, an item opens its release page ([“Mac (experimental)” in Download and updates](docs/en/INSTALL.md#mac-experimental)).
- The Unity bridge is 0.6.0 too (the Live Link exchange has not changed).

## YoluPainter 0.5.1

### 日本語

- **固まる不具合**: モデルがあり「UV の継ぎ目をまたぐ」が入のとき、ぼかし・方向ぼかしなど周りの画素を読むフィルターのスライダーを動かすと、アプリが応答しなくなっていました。こうしたフィルターを使った文書を開いたときや、アイランドごとのばらつき・アンカーを使ったときに固まることも直しました。
- **開き直すと編集できない不具合**: 焼いたメッシュマップを読む効果（エッジの摩耗・グラデーションデカールなど）を使った .ylp を開き直すと、モデルを読み終えてもテクスチャセットが読むだけのままでした（ベイクのウィンドウを開くまで）。ベイクの優先を既定から変えて焼いたマップも、開き直すと「古い」と判定されていました。
- Unity のブリッジも 0.5.1 です（中身の変更はありません）。

### English

- **Freeze**: With a model loaded and "Across UV seams" on, dragging the slider of a filter that reads neighboring pixels (Gaussian Blur, Directional Blur and others) made the app stop responding. Opening a document that uses such filters, and using UV Island Variation or anchors, could also freeze.
- **Documents reopening read-only**: A .ylp that uses effects reading baked mesh maps (Edge Wear, Gradient Decal and others) stayed read-only after reopening, even after the model finished loading, until the bake window was opened. Maps baked with a non-default bake priority were also judged stale after reopening.
- The Unity bridge is 0.5.1 too (no changes inside).

## YoluPainter 0.5.0

### 日本語

- **テキストツール**（`T`）: キャンバスで打ってテキストレイヤーを作り、あとからフォント・サイズ・色・行間・字間・揃え・折り返しを直せます。フォントは同梱の 2 つ・PC に入っているフォント・ファイルから選べます。フォントは .ylp に入れず、見つからないときは描いた画素のまま見せます。ステンシルを押したまま動かすキーは `Y` に移りました。
- **効果**: フィルターを 10 種（値の切り出し・値の幅・ノイズに沿ったぼかし・方向ぼかし・ゆがみ・太らせる・細らせる・輪郭の検出・ハイパス・メディアン・グロー）、ジェネレーターを 5 種（模様・ライト・マスクの組み立て・画像・アイランドごとのばらつき）追加しました。「フィルターを追加」と「ジェネレーターを追加」の入り口を分け、レイヤーとマスクのどちらに付けるかはサムネイルで選びます。ぼかし・シャープは UV の継ぎ目をまたいで、3D で隣の面の画素を読みます。
- **パス**: 1 つのレイヤーに何本ものパス・角と取っ手・種類（ストローク・塗り・指先・消しゴム・リボン）・筆先・対称。塗りつぶしレイヤーにもパスを置けます。
- **塗りつぶし**: 点のグラデーション（3D ビューと 2D で点を置く）、画像の異方性のフィルター、移動・回転・大きさを 1 つにまとめたギズモ。
- **ツールの並び**: 左のツールバーとブラシのグループを、追加・削除・名前の変更・並べ替え・ほかのツールへの移動で自由に組み替えられます。並びは設定のフォルダの `tools.json` に残ります（0.4.x の並びは初回に引き継ぎます）。
- **別ウィンドウ**: ドックのパネルを OS の別ウィンドウへ出して、別のモニターに置けます。メニューバーに「ウィンドウ」を追加し、パネルの一覧と「パネルの並びを戻す」（「表示」から移しました）を置きました。
- **アクション**: レイヤー・マスク・効果の操作を、コマンドライン・MCP と同じ命令の列として記録し、取り消し 1 回で戻せる形で再生します（「ウィンドウ」→「アクション」）。
- **アセット**: 塗りつぶしレイヤーをマテリアルとしてライブラリへ保存し、置けます。プロジェクトの品は「アセット」、自分のフォルダは「ライブラリ」と呼ぶようにしました。
- **ポーズ**: FBX の中のテイク（アニメ）とフレームを選んで、そのポーズにできます。
- **重なった UV**: ベイクで重なったテクセルにどのアイランドの値を焼くかを選べます。重なりを 2D のキャンバスとベイクのウィンドウで見られます。
- **Live Link**: ファイルの受け渡しに作り直しました。Unity は FBX の場所と値を渡し、スタンドアロンが FBX と絵を自分で読みます。Color の元の絵が PSD ならレイヤーのまま入れ、送り直しで元の絵が変わったら、触っていないテクスチャセットへ入れ直します。**Unity のブリッジも 0.5.0 に上げてください**（Unity の中で描く機能は外し、Live Link とマテリアルへの適用だけのパッケージになりました）。
- **MCP**: アプリが `127.0.0.1` の HTTP で MCP を受けます（設定で入れたときだけ）。Claude Code・Codex のプラグインと .mcpb は、起動しているアプリへつなぎます。
- **大きな文書**: メモリの上限を超えたタイルをディスクへ逃がして、続けて描けます。
- **知らせとログ**: 知らせに種類と出どころを付け、断り・失敗は「何が（なぜ）」の 1 文にしました。注意と失敗は「ログ」のパネルに残ります。
- **色のウィンドウ**: 色の値の欄を押すと、その場で色相の円・16 進・描画色・カラーセットから当てられます。
- **速さ**: 全レイヤーの結合・PSD の取り込み・PNG の書き出し・PSD の保存の確かめ・合成（1 スレッドで 1.6〜2.2 倍）・Normal のチャンネル・カラーバランス・色相/彩度・ブラシを速くしました。
- **描き心地**: 描いている間にパネルが灰色になってチカチカしないようにしました。キャンバスと 3D ビューを並べているときも、手ぶれ補正などの 2D の設定を変えられます。描いている線と画面の反応の遅れを少し縮めました。
- **言語**: 初めての起動は OS の言語に合わせ、日本語でなければ英語で始めます。
- **そのほか**: 3D ビューの表示のテクスチャを UV の外へ塗り広げ、離れて見てもアイランドの縁がにじまないようにしました。光の強さ 1 は Unity のディレクショナルライトと同じ明るさです。Linux では Wayland のデスクトップでも X11（XWayland）で開きます。手動の ID の色を .ylp に保存できるようになりました。
- **互換**: 新しい機能（テキストレイヤー・パスの一覧・0.5.0 の効果・点のグラデーション・継ぎ目の設定・ベイクの優先）を使った .ylp は新しい版で保存され、0.4.x と Unity 版では開けません。使っていない文書は今までどおりの版で保存します。合成の計算を変えたので、保存済みの文書の合成モードを重ねた所で、ごく一部の画素が 1 段変わることがあります。大きな PNG の書き出し（おおよそ 512 × 512 以上）はバイト列が変わります（画素は同じ）。

### English

- **Text tool** (`T`): Type on the canvas to create a text layer, and change its font, size, color, line spacing, tracking, alignment and wrapping later. Pick a bundled font, a font installed on your PC, or a font file. Fonts are not stored in the .ylp; when a font cannot be found, the drawn pixels are kept. Holding the key to move the stencil is now `Y`.
- **Effects**: 10 new filters (Histogram Scan, Histogram Range, Slope Blur, Directional Blur, Warp, Dilate / Erode, Edge Detect, High Pass, Median, Glow) and 5 new generators (Pattern, Light, Mask Builder, Image, UV Island Variation). Add Filter and Add Generator are separate entrances, and thumbnails choose whether an effect goes on the layer or its mask. Blur and sharpen read across UV seams from the neighboring faces in 3D.
- **Paths**: Several paths per layer, corners and handles, kinds (stroke, fill, smudge, eraser, ribbon), tips and symmetry. Fill layers can have paths too.
- **Fill layers**: Point gradients (place points in the 3D view or in 2D), anisotropic filtering for images, and one gizmo that moves, rotates and scales.
- **Tool layout**: Freely add, remove, rename, reorder and move the tools on the left toolbar and the brush groups between tools. The layout is kept in `tools.json` in the settings folder (the 0.4.x order is carried over on first start).
- **Separate windows**: Move dock panels into separate OS windows and place them on another monitor. A new Window menu lists the panels and holds Reset Panel Layout (moved from View).
- **Actions**: Record layer, mask and effect operations as a list of the same commands as the command line and MCP, and play them back as one undo step (Window → Actions).
- **Assets**: Save a fill layer as a material in the library and place it. Project items are now called Assets, and your own folder is the Library.
- **Pose**: Pick a take (animation) and frame inside the FBX to use that pose.
- **Overlapping UVs**: Choose which island's value bakes into overlapping texels, and see the overlaps on the 2D canvas and in the bake window.
- **Live Link**: Rebuilt on file exchange. Unity passes the FBX location and values, and the standalone reads the FBX and images itself. A PSD as the Color source comes in with its layers, and when the source image changes on resend, untouched texture sets are refilled. **Update the Unity bridge to 0.5.0 as well** (painting inside Unity was removed; the package now only does Live Link and applying to materials).
- **MCP**: The app serves MCP over HTTP on `127.0.0.1` (only when enabled in the settings). The Claude Code and Codex plugins and the .mcpb connect to the running app.
- **Large documents**: Tiles beyond the memory limit move to disk, so you can keep painting.
- **Notices and log**: Notices show their kind and source, refusals and failures are one sentence saying what and why, and warnings and failures stay in the Log panel.
- **Color window**: Clicking a color value opens a color window right there, with the hue wheel, hex, the paint colors and color sets.
- **Speed**: Faster merging of all layers, PSD import, PNG export, PSD save verification, compositing (1.6–2.2× on one thread), Normal channels, color balance, hue/saturation and brushes.
- **Painting feel**: Panels no longer flicker gray while you paint. Stabilizer and other 2D settings can be changed while the canvas and the 3D view are side by side. The delay between your input and the stroke and UI on screen is a little shorter.
- **Language**: The first start follows the OS language, and starts in English unless it is Japanese.
- **Other**: The 3D view's display textures are padded beyond the UVs so island edges do not bleed from a distance. Light intensity 1 matches a Unity directional light. On Linux, the app opens through X11 (XWayland) on Wayland desktops. Manual ID colors are now saved in the .ylp.
- **Compatibility**: A .ylp that uses the new features (text layers, path lists, 0.5.0 effects, point gradients, the seam setting, bake priority) is saved in a newer version that 0.4.x and the Unity version cannot open. Documents that do not use them keep their version. Because compositing changed, a very small number of pixels where blend modes stack in saved documents may change by one step. Large PNG exports (roughly 512 × 512 and up) have different bytes (the same pixels).

## YoluPainter 0.4.0

### 日本語

- **コマンドラインと AI からの操作**: 同梱の `yolupainter-cli` で、.ylp をアプリを開かずに、またはいま開いている文書を、同じ命令（読む・見本の画像・層と効果と値の編集・書き出し・保存）で操作できます。`yolupainter-cli mcp` は MCP サーバーで、Claude Desktop（Release に `.mcpb` を付けます）・Claude Code などの AI のアシスタントからつなげます。起動中のアプリへの操作は、設定「外からの操作を受ける」を入れたときだけ受けます（[詳しくは](docs/CLI.md)）。
- **速さ**: 結果の画素は変えずに速くしました。
  - 2D のブラシ: 2〜6 倍ほど（大きなブラシほど効きます。柔らかい丸・筆先・質感・指先・ぼかし・色の混ぜ）。
  - 合成・調整・フィルター・Normal の計算を CPU の SIMD（AVX2・SSE4.1）で。Generator（エッジの摩耗・汚れ・ノイズ・グランジなど）は 5〜20 倍ほど。
  - 効果のスライダーを動かしている間は粗い絵ですぐに見せ、2D の表示は見えている所から仕上げます。キャンバスの GPU の表示が、独立したグループ・調整の層・法線・効果のある文書にも効きます。
  - 保存は裏で動き、保存している間も描けます。
- **3D の塗り**: 大きなブラシ・面の重なった所でも、ストロークを取り消さずに塗ります。隠れた所・裏の面・面の向きで弱める・継ぎ目のにじみを、ブラシの「3D」の欄で選べます。
- **選択範囲を名前を付けて残す**: 文書に残して呼び戻せます。使った .ylp は形式 8 になり、0.3.x と Unity 版では開けません（配布用に保存で除けば、形式 7 の写しになります）。
- **ポーズ**: 今のポーズを .ylp に残し、開くと戻します。ポーズのプリセット（名前を付けて残し、同じボーン名のモデルへ当てる。左右反転つき）。
- **3D ビュー**: アンチエイリアスとブルーム。既定のカメラはモデルの前から、光はモデルの前の斜め上から。FBX の読み込みを途中で取り消せます。
- **CLIP STUDIO のブラシ**: 入り抜き・傾き・筆先の角度とランダム・手ぶれ補正を写し、サブツールのフォルダから選んで取り込めます。素材から原寸の筆先・質感を読みます。
- **Live Link**: スタンドアロンが要るマテリアルだけを Unity に頼み、変わらない絵は送り直しません。送りが詰まったときは、Unity の操作を止めずに少し後で送り直します。Unity ブリッジも 0.4.0 にしてください。
- **PSD**: 窓に .psd を落とすと、新しいテクスチャセットとして取り込めます。
- **試験版**: 「ヘルプ → 試験版を使う」で、alpha・beta・rc の更新も受けられます。
- **Windows**: 拡大率の違う画面・画面の増減・自動で隠すタスクバーでの窓の置き場所と、ファイルや確かめの窓が後ろに回る不具合を直しました。
- **頑丈さ**: GPU の装置を失ったとき・メモリが足りないときは、作業を復旧に残し、理由を出して終わります。閉じるときに書き出しなどの仕事が走っていれば尋ねます。
- **.ylp の形式**: 形式の仕様を [docs/YLP_FORMAT.md](docs/YLP_FORMAT.md) にまとめました。

### English

- **Command line and AI assistants**: The bundled `yolupainter-cli` runs the same commands (read, preview images, edit layers, effects and values, export, save) on a .ylp without opening the app, or on the document open in the app. `yolupainter-cli mcp` is an MCP server for AI assistants such as Claude Desktop (an `.mcpb` is attached to the release) and Claude Code. The running app accepts commands only while "Accept external commands" is on in its settings ([details](docs/en/CLI.md)).
- **Speed**: Faster without changing the resulting pixels.
  - 2D brushes: about 2–6× faster, most with large brushes (soft round, tip images, textures, smudge, blur and color mixing).
  - Compositing, adjustments, filters and Normal use CPU SIMD (AVX2, SSE4.1). Generators (edge wear, dirt, noise, grunge and so on) are about 5–20× faster.
  - While you drag an effect slider, a coarse image shows at once, and the 2D view finishes the visible area first. The canvas GPU display now also covers isolated groups, adjustment layers, normals and documents with effects.
  - Saving runs in the background, and you can keep painting while it saves.
- **3D painting**: Large brushes and overlapping faces no longer cancel strokes. Choose how hidden areas, back faces, facing angle falloff and seam bleeding behave in the brush's "3D" section.
- **Saved selections**: Name a selection, keep it in the document and recall it. A .ylp that uses them becomes format 8, which 0.3.x and the Unity version cannot open (Save for Distribution can leave them out for a format 7 copy).
- **Pose**: The current pose is saved in the .ylp and restored on open. Pose presets: name a pose and apply it to models with the same bone names, with mirroring.
- **3D view**: Anti-aliasing and bloom. The default camera looks at the model's front, and the light comes from above in front. FBX loading can be cancelled.
- **CLIP STUDIO brushes**: Taper, tilt, tip angle and its randomness, and stabilization are carried over, and brushes can be picked from a sub tool folder. Full-size tips and textures are read from the material files.
- **Live Link**: The standalone asks Unity only for the materials it needs and does not resend unchanged images. When sending is congested, Unity resends a little later without stalling. Update the Unity bridge to 0.4.0 as well.
- **PSD**: Dropping a .psd on the window imports it as a new texture set.
- **Beta versions**: "Help → Use Beta Versions" also offers alpha, beta and rc updates.
- **Windows**: Fixed window placement across displays with different scaling, displays being added or removed, and auto-hiding taskbars, and file and confirmation dialogs opening behind the window.
- **Robustness**: When the GPU device is lost or memory runs out, your work is kept for recovery and the app quits with the reason. Closing the app asks first if an export or similar job is running.
- **.ylp format**: The format specification is now in [docs/YLP_FORMAT.md](docs/YLP_FORMAT.md).

## YoluPainter 0.3.2

### 日本語

- **保存**: 開いている .ylp を外で名前を変える・動かす・消す・置き換えても、別名で保存できます。保存の途中でアプリが落ちても、途中で切れた退避や一時ファイルが次の保存で片付きます。Windows で保存先がほかのアプリに一時的に掴まれていても、少し待ってやり直します。
- **メモリ**: 自動の上限を物理メモリに見合う値に上げました（レイヤーのメモリは物理メモリの半分）。設定の「レイヤーの画素」は「レイヤーのメモリ」と呼びます。
- **取り込みの上限**: .ylp に保存できない大きさ（1 辺 8192 を超える）・層の数（2048 を超える）・グループの入れ子（64 段を超える）の PSD は、取り込む前に理由を出して断ります。Live Link でマテリアルが 64 を超えるときは 64 までセットを作り、数を知らせます。
- **Live Link**: スタンドアロンを最小化していても動きます。Unity で発光のテクスチャが空のマテリアルも、3D ビューで光ります。Unity の「Open in YoluPainter」が、変えた Link name で起動します。
- **lilToon**: スロットの選択肢から「新しいチャンネル」を作って割り当てられます。
- **選択**: 選択があるときの Esc で選択を解除します。
- **そのほか**: ネットワーク上のモデルの参照は、開くときに自動で読みに行きません。Ctrl+- で画面全体が縮まなくなりました。「YoluPainter について」の表示と、画面の文の言葉を直しました。

### English

- **Saving**: You can save under another name even after the open .ylp was renamed, moved, deleted or replaced outside the app. Leftovers from a save interrupted by a crash are cleaned up by the next save. On Windows, saving retries briefly when another app holds the file.
- **Memory**: Automatic limits now follow physical memory (layer memory is half of it). "Layer pixels" is now called "Layer memory".
- **Import limits**: PSDs that cannot be saved as .ylp (edge over 8192, more than 2048 layers, groups nested over 64 levels) are refused before import. Live Link creates at most 64 sets and tells you how many were left out.
- **Live Link**: Works while the standalone is minimized. Materials whose emission texture is empty in Unity now glow in the 3D view. "Open in YoluPainter" in Unity starts the standalone with the changed Link name.
- **lilToon**: Slots can create and assign a new channel.
- **Selection**: Esc deselects when there is a selection.
- **Other**: Network paths to models are not read automatically when opening. Ctrl+- no longer shrinks the whole UI. Fixed the About text and wording in messages.

## YoluPainter 0.3.1

### 日本語

- **アンインストール**: 「設定と復旧のデータも削除」で、アプリが作り直せる物（設定・窓の配置・復旧・クラッシュの記録・キャッシュ）だけを消し、個人のライブラリ・ブラシ・サブツール・グラデーション・カラーセットは残します（[詳しくは](docs/INSTALL.md)）。
- **更新**: ほかの YoluPainter の窓が開いているときは更新を断ります（閉じてからもう一度押せば、落とした更新がすぐ入ります）。インストーラーが待ちきれなかったときも、今のアプリを起こし直します。
- **クラッシュの記録**: 呼び出しの履歴に番地と実行ファイルの基底を残し、Release に PDB を付けます。
- **3D で描くときの知らせ**: 面が重なりすぎて取り消したときなどの文を、使う人の言葉にしました。

### English

- **Uninstall**: "Also delete settings and recovery data" now removes only what the app can recreate (settings, window layout, recovery, crash logs, caches) and keeps your library, brushes, sub tools, gradients and color sets ([details](docs/en/INSTALL.md)).
- **Updates**: Updating is refused while another YoluPainter window is open (press again after closing it; the downloaded update installs right away). If the installer cannot wait for the app to close, it restarts the current app.
- **Crash logs**: Backtraces keep frame addresses and the image base, and releases include the PDB.
- **3D painting messages**: Messages such as a stroke cancelled for too many overlapping faces now use plain words.

## YoluPainter 0.3.0

### 日本語

初回リリースに含まれる機能です。Windows を主な対象とし、Mac・Linux は試用向けです。

- **2D・3D のペイント**: ブラシ、消しゴム、Windows Ink の筆圧、13 個の組み込みブラシ、ブラシの詳細設定と自分のブラシの保存。ぼかし・指先・クローン、対称、ステンシル、スポイト。3D では一部の筆先・動的設定に制限があります。
- **サブツールとツールプロパティ**: 左のドックの「サブツール」に、今の道具のサブツールの一覧・ツールプロパティ・ブラシサイズを 1 か所にまとめました。ブラシと消しゴムは別の一覧で、バケツ・ポリゴン塗りつぶし・グラデーション・図形・定規・スポイト・移動・ゆがみは設定の組のプリセット、選択の道具は同じ並びの道具です。自分のサブツールは設定のフォルダに保存できます（[詳しくは](docs/SUBTOOLS.md)）。右のプロパティは選んでいる層の中身だけ、上のオプションバーはよく使う 2〜3 項目で、どちらもツールプロパティと同じ値を見せます。
- **ブラシの取り込み**: Photoshop の ABR・PAT、GIMP の GBR・GIH・VBR、PNG の筆先を取り込み。Krita 4 の既定の筆先 76 個（CC0）を同梱。
- **レイヤーの編集**: グループ、マスク、塗りつぶし、調整（階調の反転・レベル補正・色相/彩度/明度）、クリッピング、26 種類の合成モード。複数選択、結合、4 種類のロック、移動・拡大縮小・回転・反転、取り消しとやり直し。
- **選択と塗りつぶし**: 長方形・楕円形・なげなわ・多角形・自動選択、選択範囲の合成と加工。バケツ、ポリゴン塗りつぶし、ID の色で選択、2D のグラデーション。コピー・カット・結合してコピー・ペーストと OS の画像クリップボード。
- **編集できるパス**: 2D の曲線と 3D の面に結び付くパス、点ごとの太さ、複数チャンネルの描画、ラスタライズ。モデルの差し替え時にパスを付け直し、付け直せない場合はロックに応じて画素を保持します。
- **チャンネルとマテリアル**: Color・Roughness・Metallic・Height・Normal・Emission とユーザーチャンネル。複数チャンネルを 1 回のストロークで塗るマテリアル、チャンネルごとの合成、ハイト → ノーマルと OpenGL／DirectX の法線設定。
- **プロジェクトとモデル**: 新規プロジェクトのモデル・テンプレート・解像度・法線形式・ベイクの設定、マテリアルごとのテクスチャセット、セットの追加・削除・大きさの変更、モデルの差し替えと読み直し。FBX の読み込み、骨と BlendShape によるポーズ上への描画（ポーズは保存しません）。
- **3D プレビューとベイク**: PBR マテリアル・中立・チャンネルの表示、環境と光、トーンマッピング。メッシュマップの GPU／CPU ベイク、進捗と取消、GPU が使えない場合の CPU への切り替え。古いマップの識別。GPU と CPU のベイク結果は全バイト一致ではありません。
- **非破壊の効果**: フィルター、メッシュマップを読む Generator、Anchor をレイヤーとマスクへ追加し、一覧とプロパティで編集。ノイズ・グランジ、塗りつぶしの画像と投影、デカール、ワールドスペースのグラデーション。
- **アセットの棚**: スマートマテリアル・スマートマスクの保存と配置、`.ylsmart` の取り込みと書き出し、14 個の組み込みスマートマテリアル。対応しない素材は理由を表示して配置を断ります。個人のライブラリ（設定の「棚の場所」のフォルダ。Unity 版と同じ形のフォルダで、PNG・`.ylsmart`・ブラシ・マテリアルのファイルを並べます。JPEG は並べません）をプロジェクトの棚と切り替えて見られ、画像・スマート素材・ブラシ・マテリアルをプロジェクトで使う（写しを `.ylp` に保存するので、ライブラリが無い所でも開けます）・ライブラリへ入れる・消すことができ、画像とスマート素材は文書へ置けます。ライブラリへ入れるときは、同じバイト列のファイルがあれば書きません（画像は、見終えた画像と画素が同じでも書きません）。16 ビットの PNG は 8 ビットに丸めて使い、その旨を知らせます。サムネイルは別のスレッドで作り、中身ごとにキャッシュします（枚数と大きさの上限は、整理のあいだ少し超えることがあります）。
- **保存と復旧**: `.ylp` の読み込み・保存、直前の版の退避と保持数の設定、別のアプリによる変更の検出。復旧用の世代を自動で書き、次回起動時に復旧できます。復旧が使うディスクの量には上限があり（窓の「使う量」。超えたぶんは、落ちた書き込みの残りを先に片付け、なお超えれば古い世代から消し、この実行と落ちた実行ごとの最新は残します）、空きが少ないときは書き置きを見送ります（[詳しくは](docs/RECOVERY.md)）。読み取り専用セットの元データや未知の追加エントリを保存時に保持します。
- **画像の受け渡し**: RGB8 PSD のレイヤー・グループ・単色の塗りつぶし・対応する調整・マスク・クリッピング・ロックを、元のファイルへ書き戻さない写しとして取り込み（ファイルは流して読み、大きさの上限は設定の「レイヤーの画素」の予算から決まります。レイヤー効果・スマートオブジェクト・未対応の調整など取り込めないもの、無視するものは、取り込む前に層の名前つきで確かめます）、チャンネルごとの書き出し。フィルター・Generator・画像・パスなど PSD に形の無いものは画素にして書き、刻みの間の調整は丸め、グラデーションマップの値のカーブは停止点に展開します。した事は書く前の確かめの窓に層の名前つきで並びます。書き出す PSD は RLE（PackBits）で圧縮し、層を 1 枚ずつ流して書くので、大きな文書もメモリを倍にせずに書けます（上限は設定の「レイヤーの画素」の予算から。PSD の 1 辺は 30000 まで）。チャンネル別 PNG と全チャンネルの書き出し、Unity Standard／URP Lit・HDRP Lit・lilToon 向けのテンプレート、UV の余白と AO。
- **Unity との Live Link**: 同じ PC・同じユーザーの Unity エディターからモデルを受け取り、描いた色を元アセットを変えずにマテリアルへ一時表示。接続時に双方が鍵と、互いの版・使える機能を確認します。版や機能にずれがあってもつないだままにし、メニューバー右端の印を警告の色にして、ツールチップに両方の版・どちらを上げるか・使えない機能の名前を出します（プロトコルの版が重ならないときだけ断ります）。Unity のマテリアルが確かめた lilToon なら、本物のマテリアルの値と描いていないテクスチャ（影色・マットキャップなど）を受けて、そのテクスチャセットを 3D ビューで lilToon の見た目で描きます（欄で変えた項目だけがスタンドアロンの値になり、切っても最後の値が残ります。受けた値を `.ylp` に保存するかは設定で選べ、テクスチャの画素は保存しません）。新しく作ったテクスチャセットには、Unity の元のテクスチャ（Color の流し込み先）が一番下の「元の絵」のレイヤーとして入り（入るまで Unity には出さないので、つないだ瞬間に見た目は変わりません）、その上に描けます。描いたセット・開いたプロジェクトのセットには入れません。
- **画面と設定**: 日本語・英語の表示、ドッキングするパネル、2D の拡大縮小・移動・回転・反転、対応する文書の GPU 合成と CPU への切り替え。メモリの予算・CPU のスレッド・書き出しの余白・棚の場所などを設定できます。設定は「編集 → 設定…」（Ctrl+,）にあり、節に分かれた窓で、3D ビューの回転とズームの中心も変えられます。一覧と欄のスクロールはどれも同じ振る舞い（ホイール・つまみ・溝を押す）で、ペンの押して動かす入力もマウスと同じ経路で受けます。状態の帯の右端に版・ビルドと使っているメモリを出し、直前の操作の結果と理由は帯のすぐ上に小さな知らせとして数秒（断りや失敗は長め）出て、押すと消えます。ドックの並び・浮かせた窓の位置と大きさ・窓の大きさと位置・最大化は、終わるときと変えたとき（1 秒おき）に保存して次の起動で戻します（読めない・合わない並びは、既定の並びで始めます）。
- **配布と更新**: Windows の利用者ごとのインストーラーとポータブル ZIP。選択した場合だけ起動時に更新を確認し、インストーラー版は署名つきの更新情報でダウンロードを検証して更新します。実行ファイル・インストーラーのコード署名はまだありません。インストーラー・ZIP・tar.gz には説明の文書（`docs`、日英）も入り、ネットワークが無くても読めます。

互換性: `.ylp` は形式 7 で保存し、編集したセットは通常は文書形式 21、ユーザーチャンネルを使う場合は 22、ノイズ・グランジを使う場合は 23 になります。文書形式 21 までの Unity 版（0.2.0 など）は 22・23 を含むファイルを開けません。手動の ID の色がある文書は保存できません。詳細と各機能の制限は [README](README.md) を参照してください。

### English

Features included in the first release. Windows is the primary platform; Mac and Linux support is experimental.

- **2D and 3D painting**: brushes, erasing, Windows Ink pressure, 13 built-in brushes, Brush Details, and custom brush saving. Blur, Smudge, Clone, symmetry, stencils, and Eyedropper. Some brush tip and dynamics settings are limited in 3D.
- **Sub tools and tool properties**: the Tools tab on the left shows the current tool's sub tool list, tool properties, and brush size in one place. Brushes and erasers have separate lists; Fill, Polygon Fill, Gradient, Shape, Ruler, Eyedropper, Move/Transform, and Liquify use presets of their settings; selection tools list each other. Your own sub tools are saved in the settings folder ([details](docs/SUBTOOLS.md)). The Properties panel on the right shows only the selected layer, and the options bar keeps the two or three most-used items, both showing the same values as the tool properties.
- **Brush import**: import Photoshop ABR/PAT, GIMP GBR/GIH/VBR, and PNG tips. Includes 76 default Krita 4 tips (CC0).
- **Layer editing**: groups, masks, fills, adjustments (Invert, Levels, Hue/Saturation/Lightness), clipping, and 26 blend modes. Multiple selection, merging, four lock types, moving, scaling, rotation, flipping, undo, and redo.
- **Selections and fills**: Rectangle Select, Ellipse Select, Lasso, Polygon Select, Magic Wand, selection combinations and modifications. Fill, Polygon Fill, ID Color Select, and 2D gradients. Copy, Cut, Copy Merged, Paste, and OS image clipboard support.
- **Editable paths**: 2D curves and paths bound to 3D surfaces, per-point width, multichannel painting, and rasterization. Paths are rebound when replacing a model; failed rebindings preserve pixels according to the layer locks.
- **Channels and materials**: Color, Roughness, Metallic, Height, Normal, Emission, and user channels. Paint multiple channels in one material stroke, use per-channel blending, and configure Height → Normal and OpenGL/DirectX normals.
- **Projects and models**: new-project model, template, resolution, normal format, and baking settings; texture sets per material; adding, deleting, and resizing sets; replacing and reloading models. Import FBX and paint on poses made with bones and BlendShapes (poses are not saved).
- **3D preview and baking**: PBR Material, Neutral, and Channel views, environments, lighting, and tone mapping. GPU/CPU mesh map baking with progress, cancellation, and CPU fallback when the GPU is unavailable. Stale maps are identified. GPU and CPU baking results are not byte-identical.
- **Non-destructive effects**: add filters, mesh-map generators, and anchors to layers and masks, and edit them in the list and Properties. Noise/Grunge, fill images and projection, decals, and world-space gradients.
- **Asset shelf**: save and place Smart Materials and Smart Masks, import/export `.ylsmart`, and use 14 built-in Smart Materials. Unsupported assets are refused for placement with a reason. Switch between the project shelf and your personal library (the folder set as the library location; it has the same layout as the Unity version's library folder and lists PNG, `.ylsmart`, brush and material files, but not JPEG) to use images, smart assets, brushes and materials in the project (a copy is saved in the `.ylp`, so it opens without the library), put project items into the library, or remove them; images and smart assets can be placed into the document. Adding to the library skips a file whose bytes are already there (an image whose pixels match one already looked at is skipped too). A 16-bit PNG is reduced to 8 bits when used, and a note says so. Thumbnails are made on a separate thread and cached by content (the cache's size limits can be exceeded slightly between cleanups).
- **Saving and recovery**: open/save `.ylp`, retain backups of previous versions with configurable retention, and detect changes made by another application. Automatically write recovery generations and recover them on the next launch. The disk space recovery uses is capped (“Disk space” in the window; beyond it the oldest generations are removed, keeping the newest of this session and of each crashed session), and checkpoints are skipped when the disk is nearly full ([details](docs/RECOVERY.md)). Preserve original read-only set data and unknown additional entries when saving.
- **Image exchange**: import RGB8 PSD layers, groups, solid-color fills, supported adjustments, masks, clipping, and locks as a copy that never writes back to the original file (the file is read as a stream and the size limit follows the Layer pixels budget in Settings; layer effects, smart objects, unsupported adjustments and other things that cannot be kept or are ignored are listed by layer name before importing), and export one PSD per channel. Features PSD has no form for, such as filters, generators, images, and paths, are written as pixels, adjustments between PSD's steps are rounded, and Gradient Map value curves are expanded into stops. Everything done is listed by layer name in a check window before writing. Exported PSDs are RLE (PackBits) compressed and written one layer at a time, so large documents are written without doubling memory (limits follow the Layer pixels budget in Settings; a PSD side is at most 30000 pixels). Export individual or all channels as PNGs, use Unity Standard / URP Lit, HDRP Lit, and lilToon templates, and include UV padding and AO.
- **Live Link with Unity**: receive models from a Unity Editor running as the same user on the same PC and temporarily display painted colors on materials without modifying original assets. Both ends verify the connection key and exchange their versions and supported features. A version or feature mismatch keeps the link up: the mark at the right end of the menu bar turns to the warning color, and its tooltip names both versions, which side to update and the features that are unavailable (only protocol versions that do not overlap are refused). When the Unity material is a verified lilToon material, the standalone receives the real material values and the textures it does not paint (shadow colors, MatCaps and so on) and draws that texture set with the lilToon look in the 3D View (only the items changed in the panel keep the standalone's values, and the last values stay after disconnecting; a setting chooses whether received values are saved in the `.ylp`, and texture pixels are never saved). A newly created texture set starts from the Unity original texture (the Color target) as an "Original" layer at the bottom, so the model does not change when linked (Unity does not show the set until the original is in it) and you paint over it; sets that already have painting and sets from opened projects are left alone.
- **Interface and settings**: Japanese and English, dockable panels, 2D zoom/pan/rotation/flip, GPU compositing for supported documents with CPU fallback. Configure memory budgets, CPU threads, export padding, shelf location, and other settings. Settings live under Edit → Settings… (Ctrl+,) in a window split into sections, which also sets the 3D View orbit and zoom centers. Every list and panel scrolls the same way (wheel, handle, pressing the track), and pen press-and-drag goes through the same path as the mouse. The right end of the status bar shows the version, the build and the memory in use; the result or reason of the last operation appears as a small notice just above the bar for a few seconds (longer for refusals and failures) and goes away when pressed. The dock arrangement, the position and size of floating windows, and the window size, position and maximized state are saved when you quit and as they change (about once a second) and restored at the next start; an unreadable or inconsistent arrangement falls back to the default one.
- **Distribution and updates**: per-user Windows installer and portable ZIP. Startup update checks are opt-in; the installer version verifies downloads using signed update metadata before updating. Executables and installers are not yet code-signed. The installer, ZIP and tar.gz include the documentation (`docs`, Japanese and English), so it can be read offline.

Compatibility: `.ylp` files are saved in format 7. Edited sets normally use document format 21, format 22 with user channels, or format 23 with Noise/Grunge. Unity versions supporting document formats only up to 21 (such as 0.2.0) cannot open files containing formats 22 or 23. Documents with manual ID colors cannot be saved. See the [README](README.en.md) for details and feature limitations.
