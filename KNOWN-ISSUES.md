# Known limitations · 已知问题 · 既知の制限

## English

- Similar files can rank above the one you want. Check the preview, including results marked for reference. OCR can miss mixed scripts. Japanese file filters depend on phrasing.
- Recording and video matches point to approximate times. Environmental sounds are hard to distinguish. Windows codecs affect playback. External viewers may ignore page numbers or timestamps. PDF text can be missing when fonts are unavailable.
- Some model hosts are unavailable in certain regions. Use trusted local files or a full portable ZIP. GPU consistency checks can move inference to the CPU. Check [model guidance](MODELS.md).
- Windows or organizational policy may block this [unsigned Beta](CODE-SIGNING.md). Leave protections enabled. See [security limitations](SECURITY.md).

## 简体中文

- 相似文件可能排在目标文件前面，请核对预览，尤其是标为参考的结果。简繁混排可能识别不全，日文类型筛选也受表达方式影响。
- 音视频定位是近似值，环境音容易混淆。播放受 Windows 编解码器限制，外部程序可能忽略页码或时间点。PDF 缺少可用字体时可能显示不全。
- 部分地区可能无法连接模型来源，可[导入可信文件](MODELS.zh-CN.md)或选择完整便携版。显卡一致性检查未通过时会改用 CPU。系统可能阻止未签名程序，请保留安全防护。

## 日本語

- 似たファイルが先に表示されることがあります。参考候補も含めてプレビューで確認してください。複数の文字体系が混ざる画像や、日本語の種類指定は正しく認識されない場合があります。
- 音声や動画の再生位置は目安です。環境音は取り違えることがあります。再生には Windows のコーデックが必要です。外部アプリによってはページや時刻の指定が無効です。フォントがない PDF では文字が欠ける場合があります。
- 地域によってモデルを取得できない場合は、[信頼できるファイルを取り込む](MODELS.ja.md)か、ポータブル版をご利用ください。GPU の整合性チェックに通らない場合は CPU に切り替わります。未署名のためブロックされた場合は、保護機能を無効にしないでください。
