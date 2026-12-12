# Security policy · 安全反馈 · セキュリティ方針

**Keep vulnerabilities out of public issues, discussions and pull requests.** GitHub Private Vulnerability Reporting for [SeekGrain](https://github.com/IreneStella/SeekGrain) is currently unavailable. There is currently no verified private intake address. Please keep details private until this page confirms a channel.

When enabled, use **Security → Advisories → Report a vulnerability** in this repository. Include the affected version, Windows build, installer or portable edition, impact, expected and observed behavior, and a minimal reproduction with synthetic files. Remove private paths, names, queries, documents, indexes, previews, credentials and full logs. The maintainer, [IreneStella](https://github.com/IreneStella), will coordinate disclosure. No response time or long-term support period is promised.

**简体中文**　请勿在公开 Issue、讨论或拉取请求中披露漏洞。目前尚无已验证的私密渠道。请等本页确认可用的私密渠道后再提交。请提供版本、系统、发行版本类型、影响和最小合成复现，移除个人文件、路径、查询、索引、凭据及完整日志。

**日本語**　脆弱性を Issue、ディスカッション、プルリクエストに公開しないでください。検証済みの非公開窓口はまだありません。このページで案内するまでは詳細を公開せず、バージョン、環境、影響、架空のデータによる最小限の再現手順を用意してください。個人ファイル、パス、検索語、索引、認証情報、完全なログは含めないでください。

## Known security limits

Indirect quick-xml 0.38.4 advisories remain through citationberg, hayagriva, Typst and office2pdf. Whether Office files can supply untrusted CSL data to the affected code is unclear. The reader runs separately with a 4 GiB per-process memory limit. Preview and indexing timeouts (60 and 180 seconds) measure inactivity between replies. Total processing may take longer. Repeated or malicious inputs can still exhaust resources.

Other dependency advisories remain. Avoid changing directory links or replacing directories during removal. Privileged symlinks and concurrent changes can complicate cleanup. Use the complete Windows packages. A standalone application EXE from another source cannot be verified against these package checksums. This project makes no claim of a complete security audit. [Known limits](KNOWN-ISSUES.md) · [Privacy](PRIVACY.md)
