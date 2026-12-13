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
