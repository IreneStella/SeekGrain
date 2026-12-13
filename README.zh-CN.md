# 寻微 · SeekGrain

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

寻微是一款面向 Windows 的本地多模态文件搜索应用，支持按文件名、精确文本或自然语言描述检索文档、图片、录音和视频，并定位相关页面和片段。寻微只索引用户指定的目录，所有处理均在本机完成。

**[下载 Windows 版](https://github.com/IreneStella/SeekGrain/releases)** · [快速上手](QUICKSTART.md) · [模型指南](MODELS.zh-CN.md)

![在主窗口查找海滩照片，随后从笔记中唤起全局搜索查找视频](demos/seekgrain-zh-CN.gif)

[完整演示](demos/README.md)还展示了如何用附件搜索、跳到 PDF 的相关页，以及试听录音片段。

## 核心功能

- 用自然语言描述画面，例如“海滩上奔跑的小狗”。图片中经 OCR 识别的文字也可参与检索。
- 查找文档里的原文，再查看命中片段和页码。文件名、精确字符串和语义线索共同参与搜索。
- 搜索录音或视频，预览模型建议的片段。建议位置仅供参考，音视频检索不提供逐字转录。
- 使用图片或其他支持的文件作为附件，结合文字缩小搜索范围，也可以从结果中查找相似文件。
- 按 **Ctrl+Shift+Space** 打开全局搜索框。方向键选择结果，**空格**预览，**Ctrl+Enter** 显示所在文件夹。

## 选择下载版本

[校验 SHA-256](QUICKSTART.md#sha-256) · **寻微 0.1.0-beta.3** · Windows 11 x64

Beta 3 修复了移除文件夹后重新添加时进度条提前走高的问题。新任务不再计入上一轮已处理的文件。索引完成或全部撤销后，临时加速会自动结束。 [更新说明](CHANGELOG.md) · [模型下载与 Windows 代理](MODELS.zh-CN.md)

| 文件 | 说明 |
|---|---|
| `SeekGrain_0.1.0-beta.3_x64-setup.exe` | 标准安装版，安装至当前 Windows 账户。首次使用时选择下载预设或导入本地模型。 |
| `SeekGrain_0.1.0-beta.3_x64-portable-Q8_0.zip` | 标准精度便携版，包含 Q8_0 主模型、投影和 OCR 文件。 |
| `SeekGrain_0.1.0-beta.3_x64-portable-BF16.zip` | 高精度便携版，包含 BF16 主模型、投影和 OCR 文件。 |
| `SeekGrain_0.1.0-beta.3-source.zip` | 对应的公开源码、许可及构建说明，不含模型权重和应用二进制。 |
| `SHA256SUMS.txt` | 使用 `Get-FileHash -Algorithm SHA256` 核对下载文件的完整哈希值。 |

安装或运行前，请完整阅读[最终用户协议、MIT 许可及 Microsoft 运行库条款](licenses/INSTALLER-LICENSE.txt)。安装程序在译文后附有英文原文，应用的许可窗口也可切换至英文原文。每个 Windows 账户在本机确认条款，下载模型和访问目录需另行授权。静默及被动部署须事先取得同意并传入 `/ACCEPTTERMS=1`。详见[分发条款](DISTRIBUTION-TERMS.md)。

**此 Beta 未签名**，Windows 或组织策略可能警告或阻止运行。SHA-256 仅用于核对文件完整性，请勿关闭系统防护。[签名政策](CODE-SIGNING.md)

寻微正式支持 **标准精度（Q8_0）** 和 **高精度（BF16）** 两种下载预设。默认使用 Q8_0。BF16 能保留更高的权重精度，模型文件多占约 644 MiB。在一台搭载 RTX 5060 Ti 的电脑上测试了 239 条有明确目标的查询。两种预设均有 161 条直接将目标排在首位。[模型对比与局限](MODELS.zh-CN.md)

## 开始使用

1. 安装应用或将便携版完整解压至可写目录，保留运行库和许可文件。选择界面语言并阅读条款。安装版可确认下载缺少的模型文件，或选择「使用本地模型」。
2. 只添加有权读取的目录，排除敏感内容，选择文件类型，等待首次索引完成。可暂停索引或移除目录及索引数据。
3. 输入文件名、原文或描述，选中结果并预览核实。也可以添加文件附件组合查询。
4. 在设置中调整语言、GPU 加速、索引时段和登录启动。关闭窗口后可能继续后台索引，退出请用托盘菜单。

> 寻微默认以较低的资源占用在后台建立索引，尽量减少对日常使用的影响。如果首次添加的文件较多，希望更快完成索引，可以在「设置 → 索引」中开启「以全速开始索引」。该模式在索引期间可能占用更多系统资源，请根据设备情况和使用需求选择。

在「设置 → 索引 → 模型配置」中可选择预设或导入可信的本地文件。另支持导入指定的 Q4_K_M 主模型，搭配 Q8_0 投影。验证后重启即可切换，重建向量期间搜索暂停。[正式支持与实验性组合](MODELS.zh-CN.md)

更新前请退出应用并备份数据。卸载默认保留应用数据，明确选择删除时才清除，不删除已添加目录的原始文件。便携版请备份程序旁的整个 `data` 文件夹，并把原始文件存放在该目录之外。移动便携版或调整登录启动前，请阅读[快速指南](QUICKSTART.md)。

## 隐私

解析、OCR、推理、索引和检索在本机完成。寻微没有账户系统、遥测或自动更新服务。经用户同意后，应用从 Hugging Face 下载模型。WebView2 有独立的网络服务。模型和必要运行时就绪后，核心搜索不依赖网络。

索引数据库未加密。索引、预览、OCR 文字、查询和日志可能含敏感信息，请妥善保存，避免在公开 Issue 中附上真实文件库或完整日志。[隐私说明](PRIVACY.md)

## 语言与系统要求

应用支持 **简体中文、English、日本語、繁體中文（港澳地區）、繁體中文（台灣地區）**。安装程序提供英文、简体中文、繁体中文和日文，两个地区的繁体中文共用一套安装界面。

适用于 **Windows 11 x64**，需要 Microsoft Edge WebView2 Runtime。GPU 推理使用 Vulkan，OCR 使用 Direct3D 12/WebGPU，可关闭 GPU 加速使用 CPU。代表性测试设备为 RTX 5060 Ti，性能和兼容性因设备而异。

模型库为空时，Q8_0 和 BF16 预计分别下载 **556.1 MiB** 和 **1,474.7 MiB**，五个模型文件解压后分别占 **831.2 MiB** 和 **1,475.3 MiB**。解压、索引、缓存和切换模型还需额外空间。缺少 WebView2 时，安装程序可能联网下载。[空间需求](SIZES.md)

## Beta 的局限

搜索可能遗漏文件或给出相关性较低的结果。简繁混排的 OCR、复杂日语筛选、环境声音和抽象描述的验证仍有限。音视频建议位置可能有误，外部页码、时间点跳转及媒体播放取决于查看器与编解码器支持。[已知局限](KNOWN-ISSUES.md)

测试限于一台 Windows 设备，未覆盖全新虚拟机、跨设备或实际断网环境。文档读取进程设有 4 GiB 内存上限，仍存在资源耗尽风险。quick-xml 0.38.4 等间接依赖的安全问题尚未解决。[安全说明](SECURITY.md)

## 从源码构建

在 Windows x64 上使用合法取得许可的 Visual Studio C++ 工具链、Windows SDK、Rust MSVC、Node/npm、CMake/Ninja 与 Vulkan SDK。具体版本、锁定依赖和运行时来源详见 [BUILD.md](BUILD.md)。

```powershell
Set-Location app
npm ci
& ./scripts/build-beta.ps1
```

## 致谢、许可与反馈

寻微基于 [Mesa](https://github.com/biantsh/mesa) 独立开发，保留其 Tauri + React + Rust 和 llama.cpp 基础，择优吸收 [DigUp](https://github.com/ARahim3/DigUp)、[DigUp-RS](https://github.com/Ocean572/DigUp-RS)、[DigUpPlus](https://github.com/Sucotasch/DigUpPlus) 的部分实现与交互经验。搜索使用 EmbeddingGemma 2 和既有 OCR 能力，不代表上游官方关联或背书。

寻微自有代码采用 [MIT 许可](LICENSE)，保留 Mesa 及其他上游声明。模型、Microsoft 运行库及其他第三方内容适用各自许可。[来源与义务](THIRD-PARTY.md)包括模型政策和 MPL 对应源码。

[报告问题或建议功能](https://github.com/IreneStella/SeekGrain/issues/new/choose)时，请用不含隐私信息的小样本复现。请勿在公开 Issue 中披露漏洞细节。[安全反馈说明](SECURITY.md)
