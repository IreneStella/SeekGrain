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
