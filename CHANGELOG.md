# SeekGrain 0.1.2

## English

The main window and the global search window now show matches in a single list ordered by relevance. By default, you can scroll through up to three rows. The number of files per row depends on the window width. All three rows may not fit on screen at once. If more results are available, click **Show more** once and keep scrolling.

Even if the file you want is missing, you may see many similar or unrelated files. One file type can fill all three rows. Filter by type and check the preview, especially for similar sounds and suggested playback positions. With the same precision, you can keep your 0.1.1 models and index.

## 简体中文

主窗口和全局搜索浮窗现在都将搜索结果按相关度排在同一个列表里。默认可滚动浏览最多三排，每排数量随窗口宽度变化。首屏可能放不下三排。还有结果时，点一次「查看更多」就能继续向下浏览。

库里没有目标时，也可能显示许多相似或无关的文件。同一类型可能占满前三排。可以限定文件类型，再核对预览。相似声音容易混淆，建议的播放位置也可能有偏差。沿用相同精度时，可以继续使用 0.1.1 的模型和索引。

## 日本語

メインウィンドウでもグローバル検索の小窓でも、検索結果が関連度順に一つの一覧に並ぶようになりました。最初はスクロールして最大3行まで閲覧できます。1行の件数はウィンドウの幅によって変わり、3行すべてが一度に画面に収まるとは限りません。続きがある場合は「さらに表示」を一度押すと、そのまま下へスクロールできます。

目的のファイルがなくても、似たファイルや無関係なファイルが多数表示されることがあります。最初の3行が同じ種類で埋まる場合は、種類を絞り、プレビューで確認してください。似た音は取り違えやすく、再生位置も目安です。同じ精度なら 0.1.1 のモデルとインデックスを引き続き使えます。

# SeekGrain 0.1.1

## English

When you search across all file types, SeekGrain now evaluates matches separately for each type. A long list of matching documents has less influence on which photos or videos qualify.

Strong matches come first, followed by suggestions for reference. Scroll to see the rest of the default results. Some may be below the first screen. To look further, filter by type or expand the list to see less relevant candidates.

Some file types may be absent. In a small library, fewer relevant files may appear. Recordings and similar items can still be missed or mistaken for one another. Check the preview and suggested playback position. At the same precision, you can keep your 0.1.0 models and index.

## 简体中文

不限文件类型时，寻微会分别判断各类文件是否匹配。即使有大量文档命中，图片、视频等其他类型的结果也较少受它们影响。

匹配度高的文件排在前面，后面可能还有供参考的结果。默认结果不一定都在首屏，向下滚动可继续查看。还没找到时，可以限定文件类型，或展开查看低相关候选。

某些类型可能没有结果。小文件库中显示的相关文件可能更少。录音和内容相近的文件仍可能漏掉或误判，请核对预览和建议的播放位置。 沿用相同精度时，可以继续使用 0.1.0 的模型和索引。

## 日本語

ファイルの種類を指定しない検索では、種類ごとに一致の度合いを判定するようになりました。文書が多数見つかった場合も、画像や動画の候補がその影響を受けにくくなります。

一致度の高い結果に続いて、参考候補が表示されることがあります。通常の結果が最初の画面に収まらないときは、下にスクロールしてください。見つからない場合は種類を絞るか、関連度の低い候補も表示してみてください。

すべての種類が表示されるとは限りません。小さなライブラリでは、関連するファイルの表示件数が減ることがあります。録音や内容の似たファイルは見落としや取り違えがあるため、プレビューと再生位置を確認してください。 同じ精度なら 0.1.0 のモデルとインデックスを引き続き使えます。

# SeekGrain 0.1.0

## English

In this first stable release, changing the query clears the old results and restarts the wait timer. You can page through matches even when the same phrase appears in many documents or in text recognized by OCR.

Compared with Beta 3, a late reply from an earlier search can no longer take over paging or preview positioning. Chinese queries such as “错误代码 10061” and “故障代码 P0300” keep the number and no longer trigger the source code filter. You can still choose a file type explicitly.

The model pair and index format are unchanged at the same precision. Semantic search can still miss files or return unrelated results, especially in small libraries. Check the preview. OCR can misread text.

## 简体中文

首个正式版修复了换词后旧结果残留的问题，等待时间也会重新计算。即使同一短语出现在许多文档正文或图片识别文字中，也能翻页查看这些匹配。

相较 Beta 3，较早发出的请求即使晚返回，也不会干扰当前搜索的翻页和预览定位。输入“错误代码 10061”或“故障代码 P0300”时会保留编号，不再误选源代码筛选。手动选择的文件类型仍然有效。

保持相同精度即可沿用 Beta 3 的模型和索引格式。语义搜索仍可能漏掉目标，文件库较小时也可能返回无关结果。OCR 可能识别有误，请核对预览。

## 日本語

初の正式版です。検索語を変えると前の結果が消え、待ち時間の表示がリセットされます。多くの文書の本文や画像の認識テキストに同じ語句があっても、次のページに進んで一致するファイルを確認できます。

Beta 3 から、以前の検索の応答が遅れて届いても、現在のページ送りやプレビュー位置に影響しないようにしました。「错误代码 10061」「故障代码 P0300」などの中国語の検索では番号を保持し、ソースコードに自動で絞り込みません。ファイルの種類は手動でも指定できます。

同じ精度なら Beta 3 のモデルとインデックスを引き続き使えます。意味による検索では見落としがあり、特に小さなライブラリでは無関係な候補も表示されます。文字認識の誤りもあるため、プレビューで確認してください。

# SeekGrain 0.1.0-beta.3

## English

Beta 3 fixes the progress bar when you remove a folder and add it again. The new task no longer counts files from the previous run. A temporary speed boost ends when indexing finishes or you cancel all remaining work.

Removing one folder updates the counts for the folders you keep. If you add the same folder again right away, late results and controls from the canceled task are ignored. SeekGrain recalculates the time remaining when the task, stage, total or speed changes.

Full speed is off by default. The lightning button changes the current run only. The setting also applies to future runs. You can upgrade with the same model and index format. Windows proxy support for model downloads is unchanged.

## 简体中文

Beta 3 修复了移除文件夹后重新添加时进度条提前走高的问题。新任务不再计入上一轮已处理的文件。索引完成或全部撤销后，临时加速会自动结束。

只移除部分文件夹时，进度会按保留的范围重新计算。立即重加同一路径时，已撤销任务迟到的结果和暂停、调速请求会被忽略。任务、阶段、总量或速度改变后，寻微会重新估算剩余时间。

全速索引默认关闭。闪电按钮只调整当前任务，「以全速开始索引」设置也会影响后续任务。本次升级沿用原有模型和索引格式，保留了模型下载对 Windows 代理的支持。

## 日本語

Beta 3 では、フォルダーを対象から外して再登録したときに、前回の処理件数が進捗に加算される問題を修正しました。インデックス作成が完了するか、残りの処理をすべて取り消すと、一時的な高速モードは解除されます。

一部のフォルダーを対象から外すと、残った範囲で進捗を計算し直します。同じフォルダーをすぐに再登録しても、取り消した処理の結果や一時停止・速度変更の指示は引き継ぎません。タスク、処理段階、総件数、速度が変わると、残り時間を再計算します。

高速モードは既定でオフです。稲妻ボタンは今回の処理だけに適用され、設定画面での変更は次回以降にも反映されます。モデルとインデックスの形式、モデル取得時の Windows プロキシ対応は従来どおりです。

# SeekGrain 0.1.0-beta.2

## English

Beta 2 fixes a timeout that could leave model downloads at 0% on networks that require a Windows proxy. SeekGrain checks the route again after each permitted redirect. Download errors now distinguish proxy configuration, authentication, timeouts, TLS, redirects, invalid resume ranges and checksum failures. Model sources, the Q8_0 default, BF16 support and the index format are unchanged. [Model downloads and Windows proxies](MODELS.md)

## 简体中文

Beta 2 修复了依赖 Windows 系统代理时模型下载可能一直停在 0% 并超时的问题。每次允许的重定向后，寻微都会重新判断连接方式。下载提示会区分代理配置、认证、超时、TLS、重定向、续传范围异常及校验失败。模型来源、默认 Q8_0、BF16 支持和索引格式保持不变。 [模型下载与 Windows 代理](MODELS.zh-CN.md)

## 日本語

Beta 2 では、Windows のプロキシが必要な環境でモデルのダウンロードが 0% のままタイムアウトすることがある問題を修正しました。許可されたリダイレクトのたびに接続経路を確認します。プロキシ設定、認証、タイムアウト、TLS、リダイレクト、再開範囲の不一致、ハッシュ検証の失敗を区別して表示します。モデルの取得先、既定の Q8_0、BF16 のサポート、インデックス形式に変更はありません。 [モデルのダウンロードと Windows プロキシ](MODELS.ja.md)

# SeekGrain 0.1.0-beta.1

- Search local documents, pictures, recordings and videos by name, phrase, description or attachment.
- Preview passages and suggested media positions. Open global search with **Ctrl+Shift+Space**.
- Choose among five interface languages. Set indexing hours, pause indexing or exclude folders.
- Choose standard Q8_0 or high-precision BF16 models, or import a compatible pair. The [installer and two portable packages](https://github.com/IreneStella/SeekGrain/releases) are unsigned.
