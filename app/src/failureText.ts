import { byLocale, t } from "./i18n";

const KNOWN = byLocale<[RegExp, string][]>(() => ([
  [/^the picture is damaged or cut off/, t("图片已损坏或不完整（文件被截断）")],
  [/^can't (open|read|decode) the picture/, t("无法解码这张图片")],
  [/^the picture is empty/, t("图片是空的")],
  [/^the picture is too thin to read/, t("图片过窄，无法识别")],
  [/locked with a password|is encrypted|has DRM/, t("文件已加密或受密码保护")],
  [/^can't read the PDF/, t("无法读取这个 PDF（可能已损坏）")],
  [/^the PDF has no text to read/, t("PDF 中没有可读的文字，也没有可识别的页面")],
  [/^there is no text in it/, t("文件中没有文字")],
  [/^it isn't text/, t("不是文本文件")],
  [/^it is minified/, t("是压缩过的代码（单行过长），不做索引")],
  [/^there is too little code in it/, t("代码太少，无法索引")],
  [/^it is too big/, t("文件过大")],
  [/^it is too short to hear/, t("音频太短")],
  [/^no sound could be decoded|^there is no sound in it/, t("无法解码其中的声音")],
  [/^Windows can't open this video|^Windows has no decoder/, t("Windows 无法打开这个视频（缺少解码器或格式不受支持）")],
  [/^no frames could be read/, t("无法读取视频画面")],
  [/^this kind of file isn't read/, t("不支持这种文件")],
  [/^can't read the file/, t("无法读取文件（可能被占用或没有权限）")],
  [/^reading it (crashed|went wrong)/, t("解析时出错，已跳过这个文件")],
  [/^reading it took too long|^reading it was stopped/, t("解析超时，已跳过这个文件")],
  [/^the model gave no (usable vector|answer)|^there is nothing in it for the model to read/, t("模型无法处理这个文件的内容")],
  [/^it looks like a key, password or credential file/, t("疑似密钥、密码或凭据文件，寻微不会打开")],
  [/^it isn't in a folder you chose to index/, t("不在已选择索引的文件夹中，寻微不会读取")],
  [/^the way to it goes through a link or junction/, t("路径经过指向所选文件夹以外的链接或联接点，已拒绝读取")],
  [/^it was moved or deleted/, t("文件已被移动或删除")],
  [/^another program has it open/, t("文件被其他程序独占，暂时无法读取")],
  [/^this video was taken out of the index/, t("这个视频已移出索引；重新启动寻微后可以再次播放")],
  [/^the folder was removed, but \d+ saved previews/, t("文件夹已移出索引，但部分预览缓存未能删除")],
  [/^it was excluded, but \d+ saved previews/, t("已排除，但部分预览缓存未能删除")],
  [/^the database's log couldn't be emptied/, t("索引数据库的日志未能清空：请关闭寻微后再清除一次")],
]));

export function failureText(reason: string): string {
  if (/[㐀-鿿]/.test(reason)) return reason;
  for (const [pattern, text] of KNOWN()) if (pattern.test(reason)) return text;
  return t("无法索引（{0}）", reason);
}
