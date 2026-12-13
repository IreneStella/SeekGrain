# 隐私 / Privacy

寻微只索引用户明确添加的目录；文件名、路径、内容片段、OCR、缩略图、向量、索引及日志保存在本机。移除目录会移除其索引，不删除原始文件。排除目录和清除索引可控制处理范围。索引数据库不加密，具有同一账户权限的软件可能读取它；请利用系统账户和磁盘保护。不要将应用数据放入共享或自动云同步目录，除非理解相应后果。

寻微不提供账户、云端推理、广告、遥测或自动更新。模型缺失时，在用户同意后从 Hugging Face 上固定提交的 ggml-org/Mesa 资源下载，并校验 SHA-256；相关主机和 CDN 能看到正常下载连接信息，例如 IP 地址。程序不会将搜索查询或用户文件作为下载内容发送。已验证模型可支持本地离线搜索。安装器可能从 Microsoft 获取 WebView2。WebView2、Windows 和用户选择打开文件的外部应用各有自己的网络及隐私行为，不能据此承诺整个系统绝对零联网。

安装版使用当前用户的 `com.seekgrain.desktop` 应用数据目录；便携版使用 `SeekGrain.exe` 相邻的 `data`。下载中断后，程序在同一次运行中可以续传并重新校验。应用日志可能包含文件路径和诊断信息，不默认上传。报告问题只提供脱敏信息或合成复现；勿附个人文件、完整索引、凭据或未经检查的日志。

第三方隐私资料：[Hugging Face](https://huggingface.co/privacy)、[Microsoft](https://privacy.microsoft.com/privacystatement)。GitHub Issues 和发行附件下载由 GitHub 处理，遵循 [GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)。

English: Processing is local to folders you explicitly authorize. Indexes, OCR text, thumbnails, vectors and logs are sensitive and are not encrypted by SeekGrain. Model downloads require consent and contact Hugging Face/CDNs; missing WebView2 may require a Microsoft download. SeekGrain has no accounts, telemetry, cloud inference or automatic updater. Third-party runtimes and external viewers have separate behavior. Removing an indexed folder does not remove originals. Review and redact reports before sharing anything on GitHub.

日本語：許可したフォルダーを端末内で処理します。索引やログは暗号化されず、機密情報を含む場合があります。モデル取得には同意が必要で、配信先に接続します。WebView2 と外部アプリの通信は別です。個人ファイルや索引を公開 Issue に添付しないでください。

繁體中文（港澳地區）：只在本機處理您授權的資料夾。索引與記錄可能包含敏感資料，程式不會將它們自動上傳。模型下載須先同意；WebView2 及外部程式有各自的通訊行為。請勿公開個人檔案或完整索引。

繁體中文（台灣地區）：僅在本機處理您授權的資料夾。索引與記錄可能包含敏感資料，程式不會自動上傳。模型下載須先同意；WebView2 與外部程式有各自的連線行為。請勿公開個人檔案或完整索引。

## Windows proxy · Windows 代理 · Windows プロキシ

A proxy may see the destination host and connection metadata. Keep proxy settings and signed links private. [Download routes](MODELS.md)

代理可能看到目标主机和连接元数据。请勿公开代理配置和带签名的链接。[下载连接方式](MODELS.zh-CN.md)

プロキシには接続先ホストと通信のメタデータが見える場合があります。設定情報と署名付きリンクは公開しないでください。[ダウンロード経路](MODELS.ja.md)
