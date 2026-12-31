<p align="center">
  <img src="assets/popik.png" width="80" alt="">
</p>

<h1 align="center">Popik</h1>

<p align="center">
  <strong>轻量的 Windows 本地文件搜索与目录跳转工具</strong><br>
  按 <kbd>Alt</kbd> + <kbd>F</kbd> 找文件，切回「打开」或「另存为」时直达刚才的文件夹。
</p>

<p align="center">
  <a href="https://github.com/htyxyt/popik/releases/latest"><strong>下载 Windows x64 便携版</strong></a> ·
  <a href="#快速上手">快速上手</a> ·
  <a href="#窗口样式">窗口样式</a> ·
  <a href="#搜索语法">搜索语法</a> ·
  <a href="#性能实测">性能实测</a> ·
  <a href="README.en.md">English</a>
</p>

<p align="center">
  <img src="assets/screenshots/results.png" width="680" alt="输入“实验”，同时找到文件夹、文档、脚本和表格">
</p>

**Popik** 取自 **pop**（弹出）和 **pick**（挑选）。想找一份表格时，弹出搜索框，输入几个字，选中就能打开。要把它作为附件发出去，也可以直接在文件对话框里搜。

Popik 使用 Rust、[CPUI](https://github.com/DEEIX-AI/cpui) 和 Win32 开发，**单个 EXE 即可运行**。无需安装、管理员权限、系统服务或其他搜索引擎。搜索和索引都在本机完成，支持简体中文和英文，采用 [MITNC-1.0 许可](LICENSE)。

Popik 支持 [13 款文件管理器](FILE_MANAGERS.md)。在 [100 万条合成记录的测试](#性能实测)中，唤起主窗口的中位耗时为 **2.40 ms**。

**0.7.0 更新**　搜索、伴随窗口和设置已切换到 CPUI。现在可以[拖动命令定制右键菜单](#自定义右键菜单)，在索引管理页直接设置每个目录的更新频率，也可以按 `Ctrl + G` 在伴随搜索栏旁选择目录。

## 快速上手

Windows x64 提供两种下载方式，任选其一。两者使用完全相同的程序。

| 下载 | 使用方法 |
| --- | --- |
| [Popik.exe](https://github.com/htyxyt/popik/releases/latest/download/Popik.exe) | 保存到可写目录，双击即可运行 |
| [完整 ZIP](https://github.com/htyxyt/popik/releases/download/v0.7.0/Popik-v0.7.0-win-x64.zip) | 解压后运行 `Popik.exe`，另含 `LICENSE` 和 `THIRD_PARTY_NOTICES.txt` |

两份许可文本也已嵌入 EXE。在程序目录打开 PowerShell，运行 `.\Popik.exe --licenses` 即可查看。这个命令不启动索引。

| 你想做什么 | 试试这样操作 |
| --- | --- |
| 找到“实验数据” | 按 `Alt + F`，输入 `实验数据`、`sysj` 或 `shiyanshuju`，用 ↑ ↓ 选择，按 `Enter` 打开 |
| 找到文件所在的文件夹 | 选中结果，按 `Ctrl + Enter`。要复制路径，按 `Ctrl + Shift + C` |
| 把文档另存到刚才浏览的目录 | 在文件管理器里进入目标目录，切回编辑器，选择“另存为”。Popik 会尝试让系统对话框直接进入该目录 |
| 在几个已打开的目录间切换 | 在系统文件对话框里按 `Ctrl + G`，选择一个目录或收藏夹。前九项也可以按数字键选择 |

第一次运行时，Popik 优先收录桌面、下载、文档和开始菜单等常用位置，再分批补齐本机内置固定盘。**建库期间就能搜索**，结果会陆续增加。完整扫描可能需要几分钟，尤其是机械硬盘上有大量目录时。

如果 `Alt + F` 与常用软件的菜单冲突，从托盘打开 **设置 → 快捷键**，点击第一行，按下新组合并保存。升级会保留原来的快捷键。

## 窗口样式

点击搜索框右上角的滑杆图标，或从托盘打开 **设置 → 窗口样式**。主窗口和伴随窗口可以独立切换。上下各选一种样式，点击 **保存**。

- **主搜索窗口**由 `Alt + F` 唤起。快捷搜索框在输入后展开，文件列表方便对比路径、日期和大小。
- **伴随搜索**跟随系统文件对话框。底部搜索框放在对话框下方，侧边文件列表在旁边显示收藏和结果。也可以单独关闭伴随搜索。

![窗口样式设置，主搜索窗口选用了文件列表，伴随搜索选用了底部搜索框](assets/screenshots/settings.png)

## 在文件对话框里选文件

假设你正在给邮件添加附件，文件管理器里已经打开了项目目录。点击“添加附件”，Popik 会尝试把标准“打开”对话框带到这个目录。对话框保持打开时，回到文件管理器，进入子目录、返回上级、切换标签页或改用另一款管理器，再切回对话框，Popik 会重新读取最近使用的管理器窗口的活动目录。

还可以在对话框下方直接输入文件名。下图中，输入拼音首字母，再限定扩展名和大小，就找到了要用的实验记录。

![底部伴随搜索栏用拼音首字母、扩展名和大小筛选文件](assets/screenshots/bottom.png)

> [!IMPORTANT]
> 在伴随搜索中选中文件并按 `Enter` 会把文件提交给当前应用的“打开”对话框，**可能直接触发发送或上传**。只想进入所在目录，请按 `Ctrl + Enter`。在“另存为”或无法确认能打开文件的对话框中，Popik 只跳转目录。

`Ctrl + G` 列出来源和路径，相同目录合并显示。伴随搜索可见时，菜单贴着搜索栏展开，空间不足时会避让。关闭伴随搜索后，目录选择仍可用，菜单沿用 Windows 样式。选择目录不会提交文件。自动跳转可以从托盘菜单暂停。

<details>
<summary>支持的 13 款文件管理器与标签页范围</summary>

支持 Windows 文件资源管理器、Arke、Total Commander、Directory Opus、Explorer++、xplorer²、Files、OneCommander、FreeCommander XE、XYplorer、Double Commander、Q-Dir 和 Pulse。可在 **设置 → 文件管理器** 中逐项开关。

- Arke 可列出所有文件夹标签和分栏。资源管理器按系统公开的标签列出。Q-Dir、Directory Opus 可列出可读窗格，Total Commander 可列出源面板和目标面板。Pulse 可列出共享数据中标记为打开的目录。
- 对 Files、OneCommander、Explorer++ 等管理器，Popik 尝试读取标签公开的完整路径。只显示短名称的标签，可能要先切到该标签一次。重名或无法核对的标签可能不显示。
- Double Commander 需要开启“在主窗口标题栏显示当前目录”，FreeCommander XE 需要把主窗口标题设为 `[path]`。
- 同一窗口切换标签页已在 Arke 和 Explorer++ 实测。多栏切换已在 Q-Dir 四栏及 Arke、Directory Opus、Double Commander、FreeCommander XE 双栏实测。
- 部分管理器需要调整标题或地址栏。应用自绘的选择器、虚拟目录、不同权限级别的窗口可能无法跟随。详见[文件管理器设置与兼容说明](FILE_MANAGERS.md)。

</details>

## 搜索语法

默认按文件名和文件夹名搜索，文件名包括扩展名。**空格表示同时满足**。例如 `实验 xlsx` 会找到名称里含有这两个词的项目，`实验 *.xlsx` 只保留扩展名为 `.xlsx` 的结果。

| 输入 | 含义 |
| --- | --- |
| `高温 传感器` | 同时包含两个词 |
| `箱线图 png` | 也能匹配 `箱线图.png.bak` 和 `箱线图png`，同理 `doc` 可以找到 `.docx` |
| `箱线图 *.png` 或 `箱线图 ext:png` | 严格限定最后的扩展名 |
| `sysj` 或 `shiyanshuju` | 用首字母或全拼查找“实验数据” |
| `"实验 记录"` | 保留词组中的空格 |
| `传感器 (高温 OR 低温) NOT 草稿` | 分组、任选和排除，也可写成 `传感器（高温｜低温）－草稿` |
| `path:论文 报告` | 父路径包含“论文”，名称匹配“报告” |
| `报告 size:>10MB` | 名称包含“报告”且大于 10 MiB 的文件 |
| `size：１ＭＢ～５ＭＢ` 或 `size:1MB..5MB` | 1 至 5 MiB，两端都包含 |
| `size：≤１０ＫＢ ext：ＴＸＴ` | 不超过 10 KiB 的 TXT 文件 |
| `类型：图片` | 查找文件名里包含“类型：图片”的项目 |
| `type:image 实验` | 查找名称包含“实验”的图片 |
| `dir:实验`、`file:报告`、`app:code` | 限定文件夹、文件或应用 |

筛选关键词只用英文，不区分大小写。字母、数字、冒号、括号、引号和运算符支持常用全角与半角写法。结果高亮显示匹配部分，主搜索支持应用优先和自定义本地快捷指令。

在“设置 → 索引管理 → 最小大小”中可隐藏过小的普通文件，默认不限。只影响主搜索与伴随搜索的结果，文件夹、应用、快捷方式和空查询的收藏列表照常显示。保存后立即生效，小文件仍会建库和更新。

指定 `size:` 条件时，本次查询忽略默认下限。支持 `>`、`>=`、`<`、`<=`、`≥`、`≤`、精确大小和范围。数值不带单位时按字节计算，KB、MB、GB、TB 均按 1024 进位。范围两端分别写单位，用 `~`、`～` 或 `..` 连接。用 `size:0` 找空文件，`size:any` 临时显示所有大小。

## 查看和操作结果

需要对比同名文件时，在 **设置 → 窗口样式** 中把主窗口改为**文件列表**。你可以对照所在文件夹、修改时间和大小，点击列标题排序，或用图钉让列表保持在最上方。

![文件列表按列显示名称、所在文件夹、修改时间和大小](assets/screenshots/list.png)

### 自定义右键菜单

右键单击结果时，菜单在鼠标指针处打开。在搜索词末尾按 `→` 时，菜单贴着选中项下方展开，空间不足时向上展开。菜单中可以收藏、复制路径、剪切、复制、粘贴、重命名、删除或查看属性。删除前会显示完整路径，默认选择“取消”。确认后由 Windows 处理回收站和系统提示。

在 **设置 → 右键菜单** 里，拖动命令即可换区或排序，点“保存”生效。“常用置顶”最多放 4 项，再拖入一项会把原来的末项移到“普通外部”。“打开”固定在普通区首行。也可以用方向键选择命令，按 `Ctrl + ↑ / ↓` 排序，按空格换区。

点击“选择示例文件”或“选择示例文件夹”，可以从“更多选项”拖出常用的 Windows 命令。Popik 只读取可用命令，不执行命令，也不在设置中保存示例路径。外层已有的可识别命令会从“更多选项”移除。子菜单和无法唯一识别的扩展命令保留在 Windows 菜单里。切换文件类型后，只显示该项目支持的命令。

<details>
<summary>查看右键菜单和分区设置</summary>

![Popik 的右键菜单和对应快捷键](assets/screenshots/result-menu.png)

![拖动命令到常用置顶、普通外部或更多选项](assets/screenshots/menu-settings.png)

</details>

<details>
<summary>窗口位置、失焦行为和收藏夹</summary>

- 快捷搜索框失焦自动收起，文件列表可选失焦收起、保持打开或始终置顶。窗口默认在鼠标所在屏幕居中，也可以分别记住上次手动拖动的位置。
- 侧边文件列表在没有输入时显示收藏，文件和文件夹分组排列，可单独开关 Windows 收藏。两种布局都跟随文件对话框移动。
- 主窗口和伴随搜索会根据所在屏幕的 DPI 调整大小。截图来自实际界面，文件和目录为示例，伴随窗口截图只显示 Popik 部分。

![窗口位置和文件列表的三种行为](assets/screenshots/behavior.png)

![侧边搜索窗按文件夹和文件分组显示收藏](assets/screenshots/side.png)

</details>

## 常用快捷键

| 默认键位 | 用途 |
| --- | --- |
| `Alt + F` | 显示或收起主搜索 |
| `Enter` / `Ctrl + Enter` | 打开选中项 / 定位到它的父目录 |
| `↑` / `↓` | 移动选择，也可在菜单中选择操作 |
| `→` / `←` | 左右移动光标。光标在末尾且未选中文字时，按 `→` 打开结果菜单。在置顶行用左右键切换操作。按 `Esc` 逐层退出菜单并保留选择。`Enter` 确认操作 |
| `Page Up` / `Page Down` | 在结果中按页移动 |
| `Home` / `End` | 跳到第一项 / 最后一项。无结果时移动输入光标 |
| `F2` | 重命名选中项，按 Esc 取消 |
| `Ctrl + Shift + C` | 复制选中项的路径 |
| `Ctrl + D` | 添加或取消收藏 |
| `Ctrl + G` | 在系统文件对话框中手动选择已打开的目录或收藏文件夹 |
| `Esc` | 先关闭结果菜单或取消重命名。再按一次收起主搜索，或从伴随搜索返回对话框 |

有结果时，`Ctrl + Home` / `Ctrl + End` 可将光标移到搜索词开头或末尾。输入法组字时由输入法处理方向键。

点击搜索窗口右上角的滑杆图标，或从托盘菜单打开设置。唤醒、定位父目录、收藏、重命名和复制路径这五项可在设置里修改。仅唤醒键全局生效，`Ctrl + G` 只在识别到系统文件对话框时临时注册。所有操作均使用单次按键或组合键。

在伴随搜索中输入时，第一次按 `Esc` 会清空搜索并返回对话框。在已获得焦点的系统对话框中按 `Esc` 可取消。

<details>
<summary>查看快捷键设置</summary>

![五项可自定义快捷键](assets/screenshots/shortcuts.png)

</details>

## 性能实测

在 Windows x64 上，Popik **0.7.0** 使用 [100 万条合成记录](src/search/index.rs)，启用索引缓存。在隔离桌面依次运行 3 个 Release 测试进程，每个进程预热 2 轮、测量 30 轮。从发送窗口消息到应用完成绘制计时，不含显示器刷新。表中两列分别取 3 组中位数的中位数和 3 组 P95 的中位数。P95 表示约 95% 的样本在该时间内完成。

| 操作 | 命中数 | 中位数 | P95 |
| --- | ---: | ---: | ---: |
| 唤起主窗口 | — | 2.40 ms | 3.53 ms |
| 输入 `sysj` | 100,000 | 31.18 ms | 35.36 ms |
| 输入 `report 010` | 2,691 | 7.16 ms | 9.69 ms |

每个进程在 2,691 条结果上连续滚动 120 次。从发送滚轮消息到绘制完成并刷新 GDI 命令队列，单次耗时中位数为 0.94 ms，P95 为 4.21 ms，不含显示器刷新。

窗口收起 1 秒后再空闲 10 秒，测试进程的私有工作集为 **54.66 MiB**，私有提交为 56.38 MiB，总工作集为 68.66 MiB。实际占用和耗时受目录数量、路径长度和后台更新等因素影响。

<details>
<summary>历史数据 · 0.4.4 版真实索引测试</summary>

在一台 Windows x64 电脑上，Popik **0.4.4** 载入包含 **1,908,870 条记录**的本地索引并就绪，用时约 **0.70 秒**。搜索后收起窗口 10 秒，测试进程的私有工作集为 **132.26 MiB**，私有提交为 140.25 MiB，总工作集为 148.82 MiB。

| 操作 | 命中数 | 中位数 | P95 |
| --- | ---: | ---: | ---: |
| 唤起主窗口 | — | 7.86 ms | 12.37 ms |
| 输入 `pdf` | 25,937 | 16.96 ms | 29.16 ms |
| 输入 `doc` | 10,150 | 11.31 ms | 13.99 ms |

这组测试使用固定的真实索引副本，关闭实时核对。Release 构建在隔离桌面预热 2 轮后测量 30 轮，从发送窗口消息计时到应用就绪，不含屏幕刷新。P95 表示约 95% 的样本在该时间内完成。恢复缓存和首次扫描磁盘是两个不同的过程。

展开结果后，`pdf` 查询的私有工作集为 130.49 MiB。输入单个字母 `e`，命中 1,324,087 项时为 143.49 MiB。这些读数是结果就绪后的采样。实际占用和延迟受目录数量、路径长度、匹配范围、后台核对及磁盘状态影响，启动期间可能更高。

</details>

<details>
<summary>复现合成测试</summary>

复测入口见[窗口测试](src/ui/gui_tests.rs)、[缓存与连续输入测试](src/search/bench.rs)和[索引并发测试](src/search/index/latency.rs)。

```powershell
$env:POPIK_BENCH_INDEX = "1m"
$env:POPIK_BENCH_CACHE = "1"
$env:POPIK_BENCH_IDLE_SECS = "60"
cargo test --release --locked --bin popik desktop_latency -- --ignored --nocapture
cargo test --release --locked --bin popik refresh_latency -- --ignored --nocapture
cargo test --release --locked --bin popik snapshot_and_typing -- --ignored --nocapture
```

</details>

## 调整搜索范围和顺序

在“设置 → 索引管理”中，三个选项分别控制收录范围和结果显示。

| 选项 | 生效方式 |
| --- | --- |
| 收录目录 | 本机固定盘、常用目录可分别开关。关闭盘符后，独立启用的常用目录和手动添加的目录仍会收录。 |
| 索引排除 | 跳过指定文件夹及全部子项。收录或排除范围变化后，保存会重建索引。 |
| 结果优先级 | 给文件或文件夹设为高、正常、低或隐藏。可逐条开关、移除或恢复默认。保存立即生效，隐藏项仍在索引里。 |

在“收录目录”中，每个目录都能单独选择更新方式。选“按间隔”后，输入整数并选择分钟、小时或天，范围为 1 分钟到 7 天。选“每天”后，按 24 小时制输入时分，也可以用加减按钮每次调整 15 分钟。只改更新计划，保存后无需重建索引。

点击该行的刷新按钮可立即更新这个目录。悬停可查看本次运行的上次扫描时间，或了解按钮暂时不可用的原因。修改收录范围后请先保存。

主搜索和伴随搜索共用优先级。默认排序先比较优先级，再按匹配程度等规则排序。手动点击列标题时按该列排序，隐藏仍有效。文件夹规则覆盖子项，路径越具体越优先。例如将工作目录设为高，将其中的归档目录设为低，就能让当前项目排在旧资料前面。

默认降低 Windows、程序安装目录、ProgramData、AppData、Windows.old 和名称以 `.`、`~`、`$` 开头的普通项目的优先级。开始菜单保留正常优先级，Recent 目录默认隐藏。规则只对已收录的项目生效。

<details>
<summary>查看优先级设置、索引更新和默认跳过的目录</summary>

![为收录目录设置更新间隔](assets/screenshots/intervals.png)

![调整结果优先级](assets/screenshots/priorities.png)

- 适用的本地固定盘使用目录变更通知。可移动盘建议选手动更新，拔盘前请等正在执行的扫描结束。
- 启动时复用有效缓存。收起主搜索时释放绘图资源，保留内存索引，下次唤醒无需重新加载。日常核对与写盘期间仍可搜索。连续打字时合并后台更新引起的重复排序。原结果移动时尽量保留选择，无法确认原项时提示重新选择，避免按回车打开其他文件。
- 只想搜索几个文件夹时，可以关闭盘符并单独添加目录。网络路径不收录，外接或类型不明的盘不会自动整盘收录。
- 遍历时跳过无权访问的目录、隐藏和系统项、重解析点，以及回收站、系统卷信息、`node_modules`、`target`、`.git`、`.venv`、`.cache`、`__pycache__` 等目录。可单独添加需要搜索的可读目录。
- 默认不添加针对特定软件的排除目录。可在“索引排除”手动添加不需要的目录。升级后，范围兼容且能自动监视全部来源时，旧索引可先用于搜索，后台再核对补齐。
- 自动监视的目录发生移动时，先移除旧路径、显示新目录，再分批补齐子项。后台核对期间也会处理通知。遇到无法访问的目录，可在“设置 → 索引管理”查看状态。
- 首次无缓存时分批显示结果。符合条件的多盘首次扫描最多并行读取三个盘。完整建库耗时取决于磁盘速度和目录数量，机械盘可能需要几分钟。扫描完成才写入完整缓存。
- “强制重建”只在设置页提供。重建中可继续输入，扫描完成后自动搜索最新内容，缓存同时在后台保存。

![重建期间仍可输入查询](assets/screenshots/indexing.png)

</details>

## 升级与便携数据

**升级时**，从托盘退出旧版，备份 `settings.json`，用新版 `Popik.exe` 替换原程序，保留同目录的配置和索引。回退到 0.2.0 时请恢复旧配置备份。从 0.3.x 升级后，索引范围扩大可能触发重新建库。

| 程序目录中的文件 | 用途 |
| --- | --- |
| `settings.json` | 设置、收藏、快捷键和自定义本地指令 |
| `index.bin` | 下次启动时复用的本地索引 |
| [`folders.txt`](config/folders.example.txt) | 可选的附加目录清单 |

这些文件可能含有私人路径。分享 Popik 时请使用 [Releases](https://github.com/htyxyt/popik/releases/latest) 中的原始 EXE 或 ZIP。

收起窗口后，Popik 释放绘图资源并保留内存索引，下次唤醒无需重新加载。鼠标悬停在托盘图标上可查看 Popik 和当前唤醒快捷键。

## 构建与结构

开发环境使用 Windows x64、Rust stable MSVC、Visual Studio C++ Build Tools 和 Windows SDK。[CPUI](https://github.com/DEEIX-AI/cpui) 在 CPU 上渲染[搜索与伴随窗口](src/ui/render/search_view.rs)、[设置页](src/ui/render/options.rs)、[结果菜单内容](src/ui/render/surface.rs)和[操作确认框](src/ui/prompt.rs)。界面使用内置布局、虚拟列表、按钮、开关、单选、下拉框、数字和时间输入控件，以及[拖放操作](src/ui/render/menu_editor.rs)，字体从 Windows 加载。Win32 负责窗口与焦点、原生文本框和输入法、菜单交互和 [Windows Shell 扩展](src/ui/shell_menu.rs)、系统托盘及全局快捷键。绘图缓冲区在首次绘制时创建，窗口收起后释放。搜索、索引和目录跳转都在本机完成。

```powershell
cargo test --release --locked
cargo rustc --release --locked --bin popik -- -C target-feature=+crt-static
.\target\release\popik.exe
```

正式打包请运行 `.\scripts\package.ps1`。脚本会替换编译时的本机源码路径，在 `dist` 生成便携目录和 ZIP。可用 `-OutputDirectory` 指定其他输出目录。

<details>
<summary>源码目录与职责</summary>

| 位置 | 职责 |
| --- | --- |
| [src/ui](src/ui) | 主窗口、伴随搜索、设置、结果操作和绘制 |
| [src/search](src/search) | 目录枚举、变更通知、定时核对、二进制缓存、查询解析与排序 |
| [src/providers](src/providers) | 内置文件管理器适配器，识别窗口并读取活动目录 |
| [src/jump](src/jump) | 跟踪前台切换，校验系统对话框，去重并执行导航 |
| [src/settings.rs](src/settings.rs)、[src/i18n.rs](src/i18n.rs) | 便携设置及双语文案 |
| [src/favorites.rs](src/favorites.rs)、[src/launcher.rs](src/launcher.rs)、[src/keys.rs](src/keys.rs) | 收藏、应用启动、按键绑定 |
| [assets](assets)、[build.rs](build.rs)、[scripts](scripts) | 界面资源、Windows 构建资源与打包 |

界面提交查询，后台处理匹配及目录更新，过期的查询结果不会覆盖新输入。目录来源与对话框导航分开实现，新增管理器只需在内部注册适配器并补充设置和测试，随主程序一起编译。

</details>

## 方向

优先保持久置后的唤醒和首次输入流畅，继续缩短建库时间，改善大目录更新、中文匹配、多屏定位和系统对话框兼容性，逐步验证并增加内置文件管理器支持。

范围始终是本地文件搜索与目录跳转。不会加入翻译、OCR、截图、计算器、文件预览、网页搜索、云端功能或遥测。

## 致谢与许可

感谢 [Everything](https://www.voidtools.com/)、[Listary](https://www.listary.com/)、[WinShun](https://github.com/LingCore/WinShun)、[Lertaro](https://github.com/Lertaro/Lertaro) 和 [SpaceKnife](https://github.com/DuskXi/SpaceKnife) 带来的启发。

Popik 采用 [MITNC-1.0 许可证](LICENSE)。该许可允许符合条件的使用者商用、修改和再分发，但不向 Anthropic 及许可中定义的其他排除方授予权利；具体条件以许可证为准。依赖的许可及署名见 [第三方声明](THIRD_PARTY_NOTICES.txt)。
