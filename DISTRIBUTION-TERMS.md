# Using the Windows package

Read the [end-user agreement, MIT license and complete Microsoft runtime terms](licenses/INSTALLER-LICENSE.txt) before installing or running any of the three packages. If you decline, exit without installing or using it. Windows can load runtime DLLs when it starts an executable. The application confirmation precedes product operations, including reading indexed documents, running searches and downloading models.

The installer offers a personal acceptance checkbox and Cancel. For this Windows user, a completed interactive installation records the terms version. A deployment that skips the page requires the deployer to obtain the applicable agreements in advance and pass the exact argument `/ACCEPTTERMS=1`. Place it before any `/ARGS` or final `/D=path`. Use one acceptance argument. Missing or invalid acceptance ends unattended setup with Windows error 1639. Examples for an authorized deployment:

```powershell
$setup = ".\SeekGrain_0.1.0-beta.1_x64-setup.exe"
(Start-Process $setup -ArgumentList '/S /ACCEPTTERMS=1' -Wait -PassThru).ExitCode
(Start-Process $setup -ArgumentList '/P /UPDATE /ACCEPTTERMS=1' -Wait -PassThru).ExitCode
```

That switch records the deployment decision in the command used by the deployer. It does not create a personal acceptance. Each Windows user whose local receipt is missing, unreadable or for older terms sees the complete agreement. Declining or closing exits and preserves the data. The uninstaller can run without acceptance. Model downloads and folder access have separate controls.

The local receipt contains the SHA-256 digest of the complete end-user, MIT and Microsoft runtime texts in order, using LF line endings. The localized overview is guidance only and is excluded from the digest. It is stored in the current user's Windows registry. The installed application uses one receipt. Portable copies use a receipt for their directory identity, with a path-based fallback on filesystems without stable identity. An identity-preserving move under the same account can reuse acceptance. A new copy or another account may need to confirm again. The receipt carries no name, account identifier, usage record or timestamp and is never transmitted.

## Rights and responsibilities

The [MIT license](licenses/LICENSE.txt) covers the project's own code. Preserve its complete notices and those of upstream authors. The models, OCR components, codecs, fonts and other dependencies retain their independent terms. Review the [third-party notices](THIRD-PARTY.md).

Microsoft's runtime license governs end use. A licensee distributing listed VC145 code must separately satisfy its applicable Visual Studio agreement. Community 2026 section 8 allows listed unmodified object code with an application and permits authorized third-party distribution within the application. It requires primary application functionality, protective agreements for external end users and distributors, and imposes defense, indemnity and hold-harmless duties on the licensee with the stated sole-code exception. Section 8(c), trade laws and mandatory regional rights also apply. See the [original Community agreement](licenses/microsoft-vs2026-community.txt) and [official distributable list](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution).

[IreneStella](https://github.com/IreneStella) distributes Windows packages directly through the [official repository](https://github.com/IreneStella/SeekGrain). No agent or mirror is authorized by IreneStella to distribute the bundled Microsoft runtime. End-user acceptance gives no right to redistribute that runtime. Independent rights in MIT-licensed code are unchanged. Read the [complete runtime terms](licenses/microsoft-vc14-2026-runtime.txt). The [GitHub Releases](https://github.com/IreneStella/SeekGrain/releases) page also provides `LICENSE.txt` and `microsoft-vc14-2026-runtime.txt` as separate attachments.
