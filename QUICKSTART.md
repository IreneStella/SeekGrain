# Get started · 快速上手 · 快速入門 · 使い方

[Downloads](DOWNLOADS.md) · [Terms](licenses/INSTALLER-LICENSE.txt) · [Models](MODELS.md) · [模型指南](MODELS.zh-CN.md) · [モデルガイド](MODELS.ja.md) · [Privacy](PRIVACY.md)

## English

1. Check the SHA-256 before running this unsigned Beta. Read the terms. If you decline, exit. Each Windows account confirms locally. You can choose English, Simplified Chinese, 繁體中文（港澳地區）, 繁體中文（台灣地區） or Japanese.
2. Install for your account or extract the whole portable ZIP to a writable folder. Both portable editions include the required models. In the installer edition, choose **Standard** (Q8_0) or **High precision** (BF16). Approve only the missing files, or select **Use local models** and pick files or a folder. Keep the app open to resume a canceled download.
3. Add folders, select file types and exclude private subfolders. To check a result, press **Space**. **Ctrl+Shift+Space** opens global search. Pause or resume indexing from the tray. Full-speed indexing is off by default.
4. In **Settings → Index → Model settings**, select a preset or import a trusted pair. Check the source, complete missing files, verify, then restart. Changing models rebuilds vectors and pauses search. To repair a missing or damaged file, restore identical content. Local import supports the [listed Q4_K_M](MODELS.md) with the Q8_0 projector. Q5_K_M, Q6_K and mixed BF16 pairs are experimental.
5. Quit from the tray before moving or updating the app. Back up your data, including the entire portable `data` folder. Folder permissions still point to the original paths. Review them and sign-in startup after a move. Uninstalling the installed edition keeps data unless you choose to remove it.

Older versions may not recognize the current index, even after you switch back to the default Q8_0 pair. Before downgrading, quit SeekGrain, back up the entire application and all its data, and check that the target version can read the index.

## 简体中文

1. 此 Beta 未签名，运行前请核对 SHA-256、阅读协议。不同意可退出。每个 Windows 账户的确认记录只保存在本机。界面可选简体中文、繁體中文（港澳地區）、繁體中文（台灣地區）、英文和日文。
2. 安装到当前账户，或把便携版完整解压到可写目录。两种便携版已含模型。安装版首次选择标准精度 Q8_0 或高精度 BF16，确认后只下载缺少的文件。也可选「使用本地模型」导入文件或目录。取消下载后，在退出程序前重新确认可以续传。
3. 添加文件夹，选择文件类型并排除私人子目录。按空格预览结果，按 Ctrl+Shift+Space 打开全局搜索。可在托盘暂停或继续索引，默认不开启全速索引。
4. 在「设置 → 索引 → 模型配置」中选择预设或导入可信文件，核对来源、补齐文件、验证后重启。切换模型会暂停搜索并重建向量。文件缺失或损坏时，补回相同内容可保留索引。支持本地导入指定的 Q4_K_M 搭配 Q8_0 投影。[对比表](MODELS.zh-CN.md)中的 Q5_K_M、Q6_K 和两种混合精度组合仅供实验。
5. 更新或移动前先从托盘退出并备份数据。便携版请备份整个 `data` 目录。移动后请检查原有文件夹路径和登录启动设置。卸载安装版时，只有主动选择删除数据才会清除数据。

旧版可能无法识别当前索引，切回默认 Q8_0 组合也不能保证兼容。降级前请完全退出寻微，完整备份程序和数据，并确认目标版本能读取当前索引。

## 繁體中文（港澳地區）

1. 此測試版未經簽署。執行前請核對 SHA-256 並閱讀條款，不同意即可離開。同意記錄只儲存在本機目前的 Windows 帳戶。
2. 可安裝至目前帳戶，或將完整便攜版解壓至可寫入的資料夾。便攜版已備模型。安裝版首次使用可選標準精度 Q8_0 或高精度 BF16，確認後只下載缺少的檔案。亦可選「使用本機模型」，匯入檔案或資料夾。取消下載後，結束程式前再次同意即可續傳。
3. 加入搜尋資料夾，選擇檔案類型，排除私人子資料夾。按空白鍵預覽，按 Ctrl+Shift+Space 開啟全域搜尋。可在系統匣暫停或繼續建立索引。預設關閉全速模式。
4. 在設定的「模型設定」選擇預設組合或匯入可信檔案。核實來源、補齊檔案並驗證後重新啟動。轉換模型時會暫停搜尋並重建向量。補回相同內容可重用索引。支援在本機匯入指定的 Q4_K_M，配合 Q8_0 投影使用。Q5_K_M、Q6_K 及 BF16 混合組合只供實驗。
5. 更新或搬移前請從系統匣結束程式並備份資料。便攜版須備份整個 `data` 資料夾。搬移後請檢查原有路徑及登入時啟動設定。解除安裝時，除非另行選擇刪除，否則會保留資料。

舊版可能無法識別目前的索引，即使轉回預設的 Q8_0 組合也未必相容。降級前請完全結束尋微，完整備份程式及資料，並確認目標版本能讀取目前的索引。

## 繁體中文（台灣地區）

1. 這個測試版尚未簽署。執行前請核對 SHA-256，閱讀使用條款。不同意時可結束程式。同意紀錄只會儲存在本機目前的 Windows 帳戶。
2. 安裝至目前的帳戶，或將完整免安裝版解壓縮到可寫入的資料夾。免安裝版已包含模型。安裝版首次使用時可選標準精度 Q8_0 或高精度 BF16，確認後只下載缺少的檔案。也可選「使用本機模型」匯入檔案或資料夾。取消下載後，關閉程式前再次同意即可續傳。
3. 加入要搜尋的資料夾，選擇檔案類型並排除私人子資料夾。按空白鍵預覽，按 Ctrl+Shift+Space 開啟全域搜尋。可在系統匣暫停或繼續建立索引，預設關閉全速模式。
4. 在設定的「模型設定」選擇預設組合或匯入可信的檔案。確認來源、補齊檔案並驗證後重新啟動。更換模型時會暫停搜尋並重建向量。補回相同內容即可沿用索引。支援從本機匯入指定的 Q4_K_M，搭配 Q8_0 投影使用。Q5_K_M、Q6_K 和 BF16 混合組合僅供實驗。
5. 更新或移動前請從系統匣結束程式並備份資料。免安裝版請備份整個 `data` 資料夾。移動後請檢查原先的路徑和登入時啟動設定。解除安裝時，除非另外選擇刪除，否則會保留資料。

舊版可能無法辨識目前的索引，即使切回預設的 Q8_0 組合也未必相容。降版前請完全關閉尋微，完整備份程式和資料，並確認目標版本能讀取目前的索引。

## 日本語

1. このベータ版は未署名です。実行前に SHA-256 を照合し、利用条件を確認してください。同意しない場合は終了します。同意の記録は Windows ユーザーごとにこのパソコンに保存されます。
2. 現在のユーザー用にインストールするか、書き込み可能なフォルダーに ZIP 全体を展開します。ポータブル版はどちらもモデル同梱です。インストール版では初回に標準精度 Q8_0 または高精度 BF16 を選びます。同意すると不足分だけを取得します。「ローカルモデルを使う」からファイルやフォルダーを選ぶこともできます。中止した場合はアプリを終了する前に再度同意すると再開できます。
3. 対象フォルダーと種類を選び、必要に応じてサブフォルダーを除外します。Space でプレビュー、Ctrl+Shift+Space でグローバル検索を開きます。タスクトレイからインデックス作成を一時停止、再開できます。高速モードは初期設定ではオフです。
4. 設定の「モデル設定」で組み合わせを選ぶか、信頼できるファイルを取り込みます。入手元を確認して不足分を補い、検証後に再起動します。変更時は検索を一時停止してベクトルを再作成します。破損時は同じファイルを補うとインデックスを再利用できます。[指定の Q4_K_M](MODELS.ja.md) と Q8_0 プロジェクターの組み合わせはローカルから取り込めます。Q5_K_M、Q6_K、Q8_0 と BF16 を混在させる組み合わせは実験用です。
5. 更新や移動の前にタスクトレイから終了し、データをバックアップしてください。ポータブル版では `data` フォルダー全体が対象です。移動後は元のフォルダーのパスとサインイン時の起動設定を確認します。アンインストール時に削除を選ばなければデータは残ります。

既定の Q8_0 の組み合わせに戻しても、旧バージョンでは現在のインデックスを読み込めない場合があります。ダウングレードする前に尋微を終了し、アプリとすべてのデータをバックアップしてから、移行先のバージョンでインデックスを読み込めることを確認してください。
