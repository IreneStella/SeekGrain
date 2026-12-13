# Security policy · 安全反馈 · セキュリティ方針

**Keep vulnerabilities out of public issues, discussions and pull requests.** Sign in to GitHub and [report a vulnerability privately](https://github.com/IreneStella/SeekGrain/security/advisories/new).

Include the affected version, Windows build, installer or portable edition, impact, expected and observed behavior, and a minimal reproduction with synthetic files. Remove private paths, names, queries, documents, indexes, previews, credentials and full logs. The maintainer, [IreneStella](https://github.com/IreneStella), will coordinate disclosure. No response time or long-term support period is promised.

**简体中文**　请勿在公开 Issue、讨论或拉取请求中披露漏洞。请登录 GitHub，[私密报告漏洞](https://github.com/IreneStella/SeekGrain/security/advisories/new)。请提供版本、系统、发行版本类型、影响和最小合成复现，移除个人文件、路径、查询、索引、凭据及完整日志。

**日本語**　脆弱性を Issue、ディスカッション、プルリクエストに公開しないでください。GitHub にサインインして、[脆弱性を非公開で報告してください](https://github.com/IreneStella/SeekGrain/security/advisories/new)。バージョン、環境、影響、架空のデータによる最小限の再現手順を用意してください。個人ファイル、パス、検索語、索引、認証情報、完全なログは含めないでください。

## Known security limits

Indirect quick-xml 0.38.4 advisories remain through citationberg, hayagriva, Typst and office2pdf. Whether Office files can supply untrusted CSL data to the affected code is unclear. The reader runs separately with a 4 GiB per-process memory limit. Preview and indexing timeouts (60 and 180 seconds) measure inactivity between replies. Total processing may take longer. Repeated or malicious inputs can still exhaust resources.

Other dependency advisories remain. Avoid changing directory links or replacing directories during removal. Privileged symlinks and concurrent changes can complicate cleanup. Use the complete Windows packages. A standalone application EXE from another source cannot be verified against these package checksums. This project makes no claim of a complete security audit. [Known limits](KNOWN-ISSUES.md) · [Privacy](PRIVACY.md)
