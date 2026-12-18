# Known limitations · 已知问题 · 既知の制限

## English

- Some file types may be absent. In a small library, fewer relevant files may appear. Recordings and similar items can still be missed or mistaken for one another. Check the preview and suggested playback position.
- HTTP CONNECT was tested. HTTPS proxy endpoints are recognized but unverified. PAC/WPAD, enterprise authentication and TLS inspection remain unverified. SeekGrain has no proxy sign-in dialog, SOCKS support or browser extension integration. It follows up to six HTTPS redirects to listed Hugging Face hosts. Changes to delivery domains can interrupt downloads. [Model downloads and Windows proxies](MODELS.md)
- A small library can show unrelated results even when nothing matches your description. Similar files can rank above the one you want. Check the preview, including results marked for reference. OCR can miss mixed scripts. Japanese file filters depend on phrasing.
- Recording and video matches point to approximate times. Environmental sounds are hard to distinguish. Windows codecs affect playback. External viewers may ignore page numbers or timestamps. PDF text can be missing when fonts are unavailable.
- Some model hosts are unavailable in certain regions. Use trusted local files or a full portable ZIP. GPU consistency checks can move inference to the CPU. Check [model guidance](MODELS.md).
- Windows or organizational policy may block this [unsigned release](CODE-SIGNING.md). Leave protections enabled. See [security limitations](SECURITY.md).

## 简体中文

- 某些类型可能没有结果。小文件库中显示的相关文件可能更少。录音和内容相近的文件仍可能漏掉或误判，请核对预览和建议的播放位置。
- 实测覆盖 HTTP CONNECT。程序能识别 HTTPS 代理端点，尚未实测这类端点、PAC/WPAD、企业认证或 TLS 检查环境。没有代理登录窗口，不支持 SOCKS 或浏览器扩展代理。下载最多跟随 6 次 HTTPS 重定向，仅允许清单中的 Hugging Face 相关主机。分发域名变化可能中断下载。 [模型下载与 Windows 代理](MODELS.zh-CN.md)
- 在较小的文件库中，即使没有符合描述的文件，也可能看到无关结果。相似文件可能排在目标文件前面，请核对预览，尤其是标为参考的结果。简繁混排可能识别不全，日文类型筛选也受表达方式影响。
- 音视频定位是近似值，环境音容易混淆。播放受 Windows 编解码器限制，外部程序可能忽略页码或时间点。PDF 缺少可用字体时可能显示不全。
- 部分地区可能无法连接模型来源，可[导入可信文件](MODELS.zh-CN.md)或选择完整便携版。显卡一致性检查未通过时会改用 CPU。系统可能阻止未签名程序，请保留安全防护。

## 日本語

- すべての種類が表示されるとは限りません。小さなライブラリでは、関連するファイルの表示件数が減ることがあります。録音や内容の似たファイルは見落としや取り違えがあるため、プレビューと再生位置を確認してください。
- HTTP CONNECT で動作を確認しました。HTTPS プロキシの指定は認識しますが、実機での検証は未実施です。PAC/WPAD、企業内認証、TLS 検査も未検証です。プロキシのログイン画面はなく、SOCKS とブラウザー拡張のプロキシには対応していません。HTTPS のリダイレクトは許可リストにある Hugging Face 関連ホストへの最大 6 回に限ります。配信ドメインが変わると取得できなくなることがあります。 [モデルのダウンロードと Windows プロキシ](MODELS.ja.md)
- 小さなライブラリでは、説明に合うファイルがなくても無関係な候補が表示されることがあります。似たファイルが先に表示されることがあります。参考候補も含めてプレビューで確認してください。複数の文字体系が混ざる画像や、日本語の種類指定は正しく認識されない場合があります。
- 音声や動画の再生位置は目安です。環境音は取り違えることがあります。再生には Windows のコーデックが必要です。外部アプリによってはページや時刻の指定が無効です。フォントがない PDF では文字が欠ける場合があります。
- 地域によってモデルを取得できない場合は、[信頼できるファイルを取り込む](MODELS.ja.md)か、ポータブル版をご利用ください。GPU の整合性チェックに通らない場合は CPU に切り替わります。未署名のためブロックされた場合は、保護機能を無効にしないでください。
