# First Beta: unsigned distribution

**SeekGrain 0.1.0-beta.1 is unsigned.** The application and NSIS installer do not carry a trusted SeekGrain publisher signature. Some original third-party DLLs have their own signatures; these do not sign or endorse SeekGrain.

Windows SmartScreen, antivirus software or an organization's application-control policy may warn about or block download, installation or launch. Use the software only if your system policy permits it and you can verify its source. Do not disable protection or bypass an administrator's restrictions.

`SHA256SUMS.txt` checks whether your copy matches the published bytes. It does **not** establish publisher identity, confer reputation, prove absence of malware or replace trusted code signing. Obtain both the package and checksum from [GitHub Releases](https://github.com/IreneStella/SeekGrain/releases).

中文：首次 Beta 未签名。Windows 可能警告或阻止运行；SHA-256 只能核对字节完整性，不能证明发行者身份，亦不等同于可信代码签名。不得关闭防护或绕过组织策略。

日本語：このベータ版にはコード署名がありません。Windows の警告や組織ポリシーにより実行できない場合があります。SHA-256 はファイルの一致を確認するもので、発行者の証明や信頼されたコード署名の代わりにはなりません。保護を無効にしないでください。
