import { t } from "./index";

const notes = new Map<string, Parameters<typeof t>[0]>([
  ["The list of sensitive files never read, the shot detection by average hash, the check that the graphics card agrees with the processor, holding searches while an input method composes, and opening a found PDF at its page or a recording at its moment in a reader or player that can be told where are adapted from DigUp. The design of the indexed-folders list (adding several folders, removing one after a confirmation, the folders left out), the default search shortcut, Ctrl+Shift+Space, the indexing state and pause in the tray menu, choosing what a click on the tray icon opens, Space to preview and Ctrl+Enter to show in the folder, and the search window keeping its last search, selected, follow DigUp.", "敏感文件排除清单、基于平均哈希的镜头检测、显卡与处理器结果核对、输入法组字期间暂缓搜索，以及由支持定位的阅读器或播放器打开 PDF 命中页和媒体命中时间点，改编自 DigUp。索引文件夹列表的批量添加、确认移除与子文件夹排除，默认快捷键 Ctrl+Shift+Space，托盘索引状态、暂停与点击行为，空格预览、Ctrl+Enter 显示所在文件夹，以及保留并选中上次查询的交互，参考了 DigUp。"],
  ["Telling GB18030, Big5 and Shift_JIS text apart and indexing only between set hours of the day are adapted from DigUp-RS. The design of recording the search shortcut (saying at once why keys are refused, keeping the shortcut in use when the new one is refused) and the list of keys in the search window follow DigUp-RS.", "GB18030、Big5 与 Shift_JIS 的识别以及限定索引时段的实现改编自 DigUp-RS。快捷键录制时即时说明拒绝原因、注册失败时保留旧快捷键，以及搜索窗口按键列表，参考了该项目。"],
  ["Telling how long a search has been waiting while the model loads follows the design of DigUpPlus.", "模型加载期间显示搜索等待时间的设计参考了 DigUpPlus。"],
  ["ggml-org supplies the Q8_0 and BF16 GGUF files. Mesa also provides a zstd-compressed copy of Q8_0.", "ggml-org 提供 Q8_0 和 BF16 两种 GGUF 文件。Mesa 另提供 Q8_0 的 zstd 压缩版。"],
  ["The detector and recognizer that read the text in pictures, rewritten to run on the graphics card and compressed for Mesa.", "用于识别图片文字的检测和识别模型，已改写为支持显卡运行，并为 Mesa 压缩。"],
  ["Made for Mesa; it sorts out the lines the recognizer reads. Its author states it is Apache 2.0.", "为 Mesa 制作，用于筛选送入文字识别器的文本行。作者声明采用 Apache 2.0 许可。"],
  ["The common Chinese characters used to tell GB18030 and Big5 text apart are taken from it (kGradeLevel and kSimplifiedVariant).", "用于区分 GB18030 与 Big5 的常用汉字来自此数据库的 kGradeLevel 和 kSimplifiedVariant 字段。"],
  ["Runs the embedding model.", "运行嵌入模型。"],
  ["Runs the models that read the text in pictures. Its notices include those of Dawn, which runs it on the graphics card.", "运行图片文字识别模型。声明中也包括执行显卡运算的 Dawn。"],
  ["Compiles Dawn's shaders for Direct3D 12 (dxcompiler.dll), as Dawn v20260916.214021 pins it.", "为 Direct3D 12 编译 Dawn 着色器（dxcompiler.dll），使用 Dawn v20260916.214021 固定的版本。"],
]);

export function noticeNote(original: string) {
  const key = notes.get(original);
  return key ? t(key) : original;
}
