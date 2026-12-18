# Get started · 快速上手 · 快速入門 · 使い方

[GitHub Releases](https://github.com/IreneStella/SeekGrain/releases) · [Terms](licenses/INSTALLER-LICENSE.txt) · [Storage](SIZES.md) · [Models](MODELS.md) · [模型指南](MODELS.zh-CN.md) · [モデルガイド](MODELS.ja.md) · [Privacy](PRIVACY.md)

Windows 11 x64 · Microsoft Edge WebView2 Runtime

## SHA-256

```powershell
(Get-FileHash -Algorithm SHA256 -LiteralPath '.\SeekGrain_0.1.2_x64-setup.exe').Hash
```

- **English** — Get one Windows package and `SHA256SUMS.txt` from the same release. Open PowerShell in the download folder and replace the example filename with the exact EXE or ZIP name. Run the command and compare all 64 hexadecimal characters with the entry for that filename, ignoring letter case. If the entry is missing or differs, do not run or extract the file.
- **简体中文** — 从同一版本的附件中任选一个 Windows 软件包，并下载 `SHA256SUMS.txt`。在下载目录打开 PowerShell，将示例文件名换成实际的 EXE 或 ZIP 文件名。运行命令，核对清单中同名文件的全部 64 个十六进制字符，字母不区分大小写。找不到对应条目或结果不符时，请勿运行或解压。
- **繁體中文（港澳地區）** — 從同一版本下載一個 Windows 軟件包及 `SHA256SUMS.txt`。在下載資料夾開啟 PowerShell，將範例檔名換成實際的 EXE 或 ZIP 檔名。執行指令，核對清單中同一檔名的全部 64 個字元，英文字母不分大小寫。如找不到對應項目或結果不符，請勿執行或解壓。
- **繁體中文（台灣地區）** — 從同一版本下載一個 Windows 軟體套件及 `SHA256SUMS.txt`。在下載資料夾開啟 PowerShell，將範例檔名改為實際的 EXE 或 ZIP 檔名。執行指令，比對清單中相同檔名的全部 64 個字元，英文字母不分大小寫。若找不到對應項目或結果不符，請勿執行或解壓縮。
- **日本語** — 同じリリースから Windows 用のパッケージを 1 つと `SHA256SUMS.txt` をダウンロードします。保存先のフォルダーで PowerShell を開き、例のファイル名を実際の EXE または ZIP の名前に置き換えます。コマンドを実行し、同じファイル名の行と 64 桁すべてを照合してください。英字の大文字と小文字は区別しません。該当する行がない場合や値が異なる場合は、実行も展開もしないでください。

## English

1. This release is unsigned. Keep Windows protections enabled and follow your organization’s policies. Verify the file and read `INSTALLER-LICENSE.txt` before installation or use. If you decline, exit. Each Windows account confirms locally. You can choose English, Simplified Chinese, 繁體中文（港澳地區）, 繁體中文（台灣地區） or Japanese.
2. Install for your account or extract the whole portable ZIP to a writable folder. Both portable editions include the models. With WebView2 already installed, you can start offline by running `SeekGrain.exe` in the extracted folder. Keep the folder intact. In the installer edition, choose **Standard** (Q8_0) or **High precision** (BF16). Approve only the missing files, or select **Use local models** and pick files or a folder. Keep the app open to resume a canceled download.
3. Add folders, select file types and exclude private subfolders. To check a result, press **Space**. **Ctrl+Shift+Space** opens global search. Pause or resume indexing from the tray. Full-speed indexing is off by default. The lightning button changes speed for this run only. Change the setting to use the same speed for future runs. The main window and the global search window now show matches in a single list ordered by relevance. By default, you can scroll through up to three rows. The number of files per row depends on the window width. All three rows may not fit on screen at once. If more results are available, click **Show more** once and keep scrolling. Even if the file you want is missing, you may see many similar or unrelated files. One file type can fill all three rows. Filter by type and check the preview, especially for similar sounds and suggested playback positions.
4. In **Settings → Index → Model settings**, select a preset or import a trusted pair. Check the source, complete missing files, verify, then restart. Changing models rebuilds vectors and pauses search. To repair a missing or damaged file, restore identical content. Local import supports the [listed Q4_K_M](MODELS.md) with the Q8_0 projector. Q5_K_M, Q6_K and mixed BF16 pairs are experimental.
5. Quit from the tray before moving or updating the app. Back up your data, including the entire portable `data` folder. Folder permissions still point to the original paths. Review them and sign-in startup after a move. Uninstalling the installed edition keeps data unless you choose to remove it.

To upgrade from 0.1.1, quit from the tray and back up your data. Run the new installer for the same Windows account. For portable use, extract the ZIP of the same precision separately and copy everything except `data` into the existing folder. Keep your original `data` folder intact.

Older versions may not recognize the current index, even after you switch back to the default Q8_0 pair. Before downgrading, quit SeekGrain, back up the entire application and all its data, and check that the target version can read the index.

## 简体中文

1. 此版本未签名。请保留 Windows 防护，遵守组织策略。安装或运行前请校验文件并阅读 `INSTALLER-LICENSE.txt`。不同意可退出。每个 Windows 账户的确认记录只保存在本机。界面可选简体中文、繁體中文（港澳地區）、繁體中文（台灣地區）、英文和日文。
2. 安装到当前账户，或把便携版完整解压到可写目录。两种便携版均含模型。已安装 WebView2 时，可离线运行解压目录中的 `SeekGrain.exe`，请保留整个目录。安装版首次选择标准精度 Q8_0 或高精度 BF16，确认后只下载缺少的文件。也可选「使用本地模型」导入文件或目录。取消下载后，在退出程序前重新确认可以续传。
3. 添加文件夹，选择文件类型并排除私人子目录。按空格预览结果，按 Ctrl+Shift+Space 打开全局搜索。可在托盘暂停或继续索引，默认不开启全速索引。进度条旁的闪电按钮只调整当前任务的速度。要更改后续任务的起始速度，请在设置中调整「以全速开始索引」。 主窗口和全局搜索浮窗现在都将搜索结果按相关度排在同一个列表里。默认可滚动浏览最多三排，每排数量随窗口宽度变化。首屏可能放不下三排。还有结果时，点一次「查看更多」就能继续向下浏览。库里没有目标时，也可能显示许多相似或无关的文件。同一类型可能占满前三排。可以限定文件类型，再核对预览。相似声音容易混淆，建议的播放位置也可能有偏差。
4. 在「设置 → 索引 → 模型配置」中选择预设或导入可信文件，核对来源、补齐文件、验证后重启。切换模型会暂停搜索并重建向量。文件缺失或损坏时，补回相同内容可保留索引。支持本地导入指定的 Q4_K_M 搭配 Q8_0 投影。[对比表](MODELS.zh-CN.md)中的 Q5_K_M、Q6_K 和两种混合精度组合仅供实验。
5. 更新或移动前先从托盘退出并备份数据。便携版请备份整个 `data` 目录。移动后请检查原有文件夹路径和登录启动设置。卸载安装版时，只有主动选择删除数据才会清除数据。

从 0.1.1 升级时，先从托盘退出并备份数据。安装版请在原 Windows 账户下运行新安装程序。便携版请将同精度 ZIP 解压到新目录，把其中除 `data` 外的程序文件和子目录复制到原程序目录，完整保留原有 `data`。

旧版可能无法识别当前索引，切回默认 Q8_0 组合也不能保证兼容。降级前请完全退出寻微，完整备份程序和数据，并确认目标版本能读取当前索引。

## 繁體中文（港澳地區）

1. 此版本未經簽署。請保留 Windows 防護並遵守機構政策。安裝或執行前請核對檔案並閱讀 `INSTALLER-LICENSE.txt`，不同意即可離開。同意記錄只儲存在本機目前的 Windows 帳戶。
2. 可安裝至目前帳戶，或將完整便攜版解壓至可寫入的資料夾。便攜版已備模型。如已安裝 WebView2，可離線執行解壓後資料夾內的 `SeekGrain.exe`，請保留整個資料夾。安裝版首次使用可選標準精度 Q8_0 或高精度 BF16，確認後只下載缺少的檔案。亦可選「使用本機模型」，匯入檔案或資料夾。取消下載後，結束程式前再次同意即可續傳。
3. 加入搜尋資料夾，選擇檔案類型，排除私人子資料夾。按空白鍵預覽，按 Ctrl+Shift+Space 開啟全域搜尋。可在系統匣暫停或繼續建立索引。預設關閉全速模式。進度列旁的閃電按鈕只調整這次的速度。要更改後續工作的起始速度，請在設定中調整全速模式。 主視窗與全域搜尋浮窗都依相關度排列。預設可捲動瀏覽最多三排，每排數量隨視窗寬度改變，首屏未必能同時顯示三排。還有結果時，點一次「查看更多」即可繼續向下瀏覽。即使沒有目標也可能出現無關檔案，同類檔案可能佔滿前三排。可限定類型並核對預覽。
4. 在設定的「模型設定」選擇預設組合或匯入可信檔案。核實來源、補齊檔案並驗證後重新啟動。轉換模型時會暫停搜尋並重建向量。補回相同內容可重用索引。支援在本機匯入指定的 Q4_K_M，配合 Q8_0 投影使用。Q5_K_M、Q6_K 及 BF16 混合組合只供實驗。
5. 更新或搬移前請從系統匣結束程式並備份資料。便攜版須備份整個 `data` 資料夾。搬移後請檢查原有路徑及登入時啟動設定。解除安裝時，除非另行選擇刪除，否則會保留資料。

從 0.1.1 更新時，請以原有 Windows 帳戶執行新安裝程式。便攜版請另行解壓相同精度的 ZIP，只複製 `data` 以外的檔案及資料夾至原有程式目錄。

舊版可能無法識別目前的索引，即使轉回預設的 Q8_0 組合也未必相容。降級前請完全結束尋微，完整備份程式及資料，並確認目標版本能讀取目前的索引。

## 繁體中文（台灣地區）

1. 這個版本尚未簽署。請保持 Windows 防護開啟並遵守組織原則。安裝或執行前請驗證檔案並閱讀 `INSTALLER-LICENSE.txt`。不同意時可結束程式。同意紀錄只會儲存在本機目前的 Windows 帳戶。
2. 安裝至目前的帳戶，或將完整免安裝版解壓縮到可寫入的資料夾。免安裝版已包含模型。已安裝 WebView2 時，可離線執行解壓縮後資料夾中的 `SeekGrain.exe`，請保留整個資料夾。安裝版首次使用時可選標準精度 Q8_0 或高精度 BF16，確認後只下載缺少的檔案。也可選「使用本機模型」匯入檔案或資料夾。取消下載後，關閉程式前再次同意即可續傳。
3. 加入要搜尋的資料夾，選擇檔案類型並排除私人子資料夾。按空白鍵預覽，按 Ctrl+Shift+Space 開啟全域搜尋。可在系統匣暫停或繼續建立索引，預設關閉全速模式。進度列旁的閃電按鈕只會調整這次的速度。要變更後續工作的起始速度，請在設定中調整全速模式。 主視窗與全域搜尋浮窗都依相關度排列。預設可捲動瀏覽最多三排，每排數量隨視窗寬度改變，首屏未必能同時顯示三排。還有結果時，點一次「查看更多」即可繼續向下瀏覽。即使沒有目標也可能出現無關檔案，同類檔案可能佔滿前三排。可限定類型並核對預覽。
4. 在設定的「模型設定」選擇預設組合或匯入可信的檔案。確認來源、補齊檔案並驗證後重新啟動。更換模型時會暫停搜尋並重建向量。補回相同內容即可沿用索引。支援從本機匯入指定的 Q4_K_M，搭配 Q8_0 投影使用。Q5_K_M、Q6_K 和 BF16 混合組合僅供實驗。
5. 更新或移動前請從系統匣結束程式並備份資料。免安裝版請備份整個 `data` 資料夾。移動後請檢查原先的路徑和登入時啟動設定。解除安裝時，除非另外選擇刪除，否則會保留資料。

從 0.1.1 更新時，請在原本的 Windows 帳戶下執行新版安裝程式。免安裝版請另行解壓縮相同精度的 ZIP，僅將 `data` 以外的檔案和資料夾複製到原本的程式目錄。

舊版可能無法辨識目前的索引，即使切回預設的 Q8_0 組合也未必相容。降版前請完全關閉尋微，完整備份程式和資料，並確認目標版本能讀取目前的索引。

## 日本語

1. このバージョンは未署名です。Windows の保護機能を有効にしたまま、組織のポリシーに従ってください。インストールや実行の前にファイルを照合し、`INSTALLER-LICENSE.txt` をお読みください。同意しない場合は終了します。同意の記録は Windows ユーザーごとにこのパソコンに保存されます。
2. 現在のユーザー用にインストールするか、書き込み可能なフォルダーに ZIP 全体を展開します。ポータブル版はどちらもモデルを同梱しています。WebView2 が導入済みなら、展開先の `SeekGrain.exe` をオフラインで実行できます。フォルダーは丸ごと保管してください。インストール版では初回に標準精度 Q8_0 または高精度 BF16 を選びます。同意すると不足分だけを取得します。「ローカルモデルを使う」からファイルやフォルダーを選ぶこともできます。中止した場合はアプリを終了する前に再度同意すると再開できます。
3. 対象フォルダーと種類を選び、必要に応じてサブフォルダーを除外します。Space でプレビュー、Ctrl+Shift+Space でグローバル検索を開きます。タスクトレイからインデックス作成を一時停止、再開できます。高速モードは初期設定ではオフです。進捗バーの稲妻ボタンで変更した速度は今回のみ有効です。次回以降の開始速度は設定画面で変更できます。 メインウィンドウでもグローバル検索の小窓でも、検索結果が関連度順に一つの一覧に並ぶようになりました。最初はスクロールして最大3行まで閲覧できます。1行の件数はウィンドウの幅によって変わり、3行すべてが一度に画面に収まるとは限りません。続きがある場合は「さらに表示」を一度押すと、そのまま下へスクロールできます。目的のファイルがなくても、似たファイルや無関係なファイルが多数表示されることがあります。最初の3行が同じ種類で埋まる場合は、種類を絞り、プレビューで確認してください。似た音は取り違えやすく、再生位置も目安です。
4. 設定の「モデル設定」で組み合わせを選ぶか、信頼できるファイルを取り込みます。入手元を確認して不足分を補い、検証後に再起動します。変更時は検索を一時停止してベクトルを再作成します。破損時は同じファイルを補うとインデックスを再利用できます。[指定の Q4_K_M](MODELS.ja.md) と Q8_0 プロジェクターの組み合わせはローカルから取り込めます。Q5_K_M、Q6_K、Q8_0 と BF16 を混在させる組み合わせは実験用です。
5. 更新や移動の前にタスクトレイから終了し、データをバックアップしてください。ポータブル版では `data` フォルダー全体が対象です。移動後は元のフォルダーのパスとサインイン時の起動設定を確認します。アンインストール時に削除を選ばなければデータは残ります。

0.1.1 から更新する前に、タスクトレイから終了してデータをバックアップします。インストール版は同じ Windows ユーザーで新しいインストーラーを実行します。ポータブル版は同じ精度の ZIP を別の場所に展開し、`data` 以外のファイルとフォルダーを元のアプリフォルダーにコピーします。元の `data` はそのまま残してください。

既定の Q8_0 の組み合わせに戻しても、旧バージョンでは現在のインデックスを読み込めない場合があります。ダウングレードする前に尋微を終了し、アプリとすべてのデータをバックアップしてから、移行先のバージョンでインデックスを読み込めることを確認してください。
