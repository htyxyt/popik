# <img src="assets/popik.png" width="40" alt=""> Popik

**简体中文** · [English](README.en.md) · [下载 Windows x64 便携版](https://github.com/htyxyt/popik/releases/latest)

**按一下快捷键找文件，切回“打开”对话框就到刚才的目录。**

Popik 是一个轻量的 Windows 本地文件搜索与目录跳转工具。名字取自 **pop**（弹出）和 **pick**（挑选）。希望从想起一个文件到选中它，只需要弹出、输入、挑选这几步。

Windows x64 · 单个 EXE 即可运行 · 普通用户权限 · 离线使用 · 简体中文 / English · MIT

![键入“实验”后展开的快捷搜索框](assets/screenshots/results.png)

## 开始使用

从 [Releases](https://github.com/htyxyt/popik/releases/latest) 下载 Windows x64 压缩包，解压到有写入权限的目录，直接运行 `Popik.exe`。无需安装，也不需要管理员权限、后台服务或其他搜索引擎。

1. 按 `Alt + F`，输入文件名、拼音或首字母。用上下键选择，按 `Enter` 打开，按 `Ctrl + Enter` 打开所在位置。
2. 打开设置，在“索引管理”里添加工作目录。默认范围包括桌面、文档、下载和开始菜单程序目录。
3. 在文件管理器里进入一个文件夹，再到其他应用里调出系统“打开”对话框。Popik 会尝试带你到刚才的文件夹。保持对话框打开，回到文件管理器换一个目录，再切回来，对话框也会跟过去。

**从旧版升级**　先从托盘退出 Popik，备份 `settings.json`，保留原目录中的设置与索引，再替换 EXE。新版保存快捷键的格式有变化，若回退到 0.2.0，请恢复备份。已保存的唤醒键继续生效。要更换唤醒键，从托盘打开“设置 → 快捷键”，点击第一行并按下新组合，然后保存。`Alt + F` 可能与其他应用的文件菜单冲突。

支持 Windows 文件资源管理器、Arke、Total Commander、Directory Opus、Explorer++、xplorer²、Files、OneCommander、FreeCommander XE、XYplorer、Double Commander、Q-Dir 和 Pulse。每种来源可以独立关闭。部分管理器需要调整标题或地址栏。详见[文件管理器设置与兼容边界](FILE_MANAGERS.md)。

多栏管理器按活动窗格跟随。已分别验证 Q-Dir 四栏和 Arke、Directory Opus、Double Commander、FreeCommander XE 的双栏切换。应用自绘的文件选择器、虚拟目录和不同权限级别的窗口可能无法跟随。

## 一个主窗口，一种伴随布局

在“设置 → 窗口样式”中分别选择。长列表可用滚轮连续滚动。主窗口与伴随窗口根据所在屏幕的 DPI 调整大小和字体。主窗口快捷键只唤起选定的样式。以下截图取自程序实际界面，使用虚构的文件和目录。伴随搜索截图只展示 Popik 部分。

### 主窗口

上方的**快捷搜索框**在空闲时只有一行，输入后展开。**文件列表**一打开就显示收藏，搜索后分列显示文件名、所在目录、修改时间和大小，适合比较同名文件。

![文件列表和多条件搜索](assets/screenshots/list.png)

主窗口默认在鼠标所在屏幕的工作区居中。也可以分别记住两种样式上次手动拖动的位置。文件列表支持三种行为，快捷框保持失焦收起。

| 文件列表模式 | 切到其他应用或打开结果后 |
| --- | --- |
| 失焦收起 | 自动隐藏 |
| 保持打开 | 保留结果，允许其他窗口覆盖，方便连续打开多个文件 |
| 始终置顶 | 保留结果，显示在普通窗口上方，可用图钉临时切换 |

<details>
<summary>查看窗口行为设置</summary>

![窗口位置和文件列表的三种行为](assets/screenshots/behavior.png)

</details>

### 伴随搜索

**底部搜索栏**随系统文件对话框移动，输入关键词后展开。**侧边搜索窗**适合常用目录和文件较多的场景，空白时显示收藏。两者都跟随对话框，独立于主窗口的位置和样式。

![底部搜索栏按首字母、扩展名和大小找文件](assets/screenshots/bottom.png)

![侧边搜索窗将收藏的文件夹和文件分组](assets/screenshots/side.png)

在伴随搜索中，选中文件夹按 `Enter` 进入它。选中文件按 `Enter` 会把文件交给当前应用的“打开”对话框，**可能直接触发发送或上传**。只想定位目录时请用 `Ctrl + Enter`。在“另存为”或无法确认可以打开文件时，只导航到目录。

目录跳转后，焦点留在系统文件对话框时，按 `Esc` 可取消“打开”或“另存为”。如果正在伴随搜索框中输入，第一次按 `Esc` 会清空搜索并返回对话框。

## 怎么搜

默认在包含扩展名的完整文件名里匹配。条件之间用空格表示同时满足，顺序不限。筛选关键词只用英文，不区分大小写。英文字母、数字、冒号、括号、引号和运算符支持常用全角、半角写法。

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

在“设置 → 索引管理 → 搜索最小文件大小”中可隐藏过小的普通文件，默认不限。只影响主搜索与伴随搜索的结果，文件夹、应用、快捷方式和空查询的收藏列表照常显示。保存后立即生效，小文件仍会建库和更新。

指定 `size:` 条件时，本次查询忽略默认下限。支持 `>`、`>=`、`<`、`<=`、`≥`、`≤`、精确大小和范围。数值不带单位时按字节计算，KB、MB、GB、TB 均按 1024 进位。范围两端分别写单位，用 `~`、`～` 或 `..` 连接。用 `size:0` 找空文件，`size:any` 临时显示所有大小。

支持匹配高亮、应用优先和自定义本地快捷指令。右键菜单提供打开所在位置、收藏、复制路径、剪切、复制、粘贴和重命名。收藏按文件夹和文件分组，可单独选择是否显示 Windows 收藏，并区分来源。

| 默认键位 | 用途 |
| --- | --- |
| `Alt + F` | 显示或收起主搜索 |
| `Enter` / `Ctrl + Enter` | 打开选中项 / 定位到它的父目录 |
| `↑` / `↓` | 移动选择，也可在菜单中选择操作 |
| `→` / `←` | 打开选中项的右键菜单 / 关闭菜单并保留选择。`Enter` 确认操作 |
| `Page Up` / `Page Down` | 在结果中按页移动 |
| `Home` / `End` | 跳到第一项 / 最后一项。无结果时移动输入光标 |
| `F2` | 重命名选中项，按 Esc 取消 |
| `Ctrl + Shift + C` | 复制选中项的路径 |
| `Ctrl + D` | 添加或取消收藏 |
| `Ctrl + G` | 在系统文件对话框中手动选择已打开的目录或收藏文件夹 |
| `Esc` | 收起主搜索，或从伴随搜索返回对话框 |

有结果时，`Ctrl + Home` / `Ctrl + End` 可将光标移到搜索词开头或末尾。输入法组字时由输入法处理方向键。

点击搜索窗口右上角的滑杆图标，或从托盘菜单打开设置。唤醒、定位父目录、收藏、重命名和复制路径这五项可在设置里修改。仅唤醒键全局生效，`Ctrl + G` 只在识别到系统文件对话框时临时注册。所有操作均使用单次按键或组合键。

![五项可自定义快捷键](assets/screenshots/shortcuts.png)

## 便携数据与索引

- 程序目录下的 `settings.json` 保存设置、收藏和快捷指令，`index.bin` 保存索引。可选的 `folders.txt` 参见[示例](config/folders.example.txt)。这些文件可能包含私人路径，分享程序时请勿打包个人数据。
- 可添加和排除目录，按目录选择自动、手动、间隔或每天定时更新。适用的本地固定盘使用目录变更通知。可移动盘建议选手动更新，拔盘前请等正在执行的扫描结束。
- 启动时复用有效缓存。收起主搜索时释放绘图资源，保留内存索引，下次唤醒无需重新加载。日常核对与写盘期间仍可搜索。连续打字时合并后台更新引起的重复排序。原结果移动时尽量保留选择，无法确认原项时提示重新选择，避免按回车打开其他文件。
- 首次建库或在“设置 → 索引管理”点击强制重建时，结果区显示等待提示。目录扫描完成后立即搜索最后一次输入，缓存同时在后台保存。全量重建不保留两份完整索引，也没有重建快捷键。
- 全部索引目录都位于可监视的固定盘时，全量扫描可临时使用一个辅助线程，最多提前打开四个目录。常规核对和增量更新不启用预读。

![重建期间仍可输入查询](assets/screenshots/indexing.png)

## 性能样本

0.3.0 在一台 Windows x64 电脑上的 Release 测试，100 万条合成记录，启用索引缓存。隔离桌面预热 2 轮后测 30 轮，统计窗口消息到应用就绪的耗时，不含屏幕刷新时间。P95 表示约 95% 的样本耗时在该值以内。

| 操作 | 中位数 | P95 |
| --- | ---: | ---: |
| 热键唤起主窗口 | 7.10 ms | 8.24 ms |
| `sysj`，命中 100,000 项 | 14.73 ms | 15.46 ms |
| `report 010`，命中 2,691 项 | 9.80 ms | 11.78 ms |

窗口隐藏并空闲 10 秒后，测试进程私有内存为 71.29 MiB，工作集为 83.35 MiB，索引缓存约 37.10 MiB。另测不带界面的查询引擎，增量更新时单条命中查询的 P95 为 2.13 ms，写缓存时为 2.06 ms。实际耗时和占用受路径长度、文件名、磁盘和匹配范围影响，合成数据不代表首次扫描真实硬盘的速度。

复测入口见[窗口测试](src/ui/gui_tests.rs)、[缓存与连续输入测试](src/search/bench.rs)和[索引并发测试](src/search/index/latency.rs)。

```powershell
$env:POPIK_BENCH_INDEX = "1m"
$env:POPIK_BENCH_CACHE = "1"
$env:POPIK_BENCH_REFRESH = "1"
cargo test --release --locked --bin popik desktop_latency -- --ignored --nocapture
cargo test --release --locked --bin popik refresh_latency -- --ignored --nocapture
cargo test --release --locked --bin popik snapshot_and_typing -- --ignored --nocapture
```

## 构建与结构

开发环境使用 Windows x64、Rust stable MSVC、Visual Studio C++ Build Tools 和 Windows SDK。窗口和消息使用 Win32，绘制使用 Direct2D 和 DirectWrite。搜索、索引和目录跳转都在本机完成。

```powershell
cargo test --release --locked
cargo build --release --locked --bin popik
.\target\release\popik.exe
```

运行 `scripts/package.ps1` 可在 `dist` 生成包含程序和许可声明的便携包。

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

## 方向

优先保持久置后的唤醒和首次输入流畅，继续缩短建库时间，改善大目录更新、中文匹配、多屏定位和系统对话框兼容性，逐步验证并增加内置文件管理器支持。

范围始终是本地文件搜索与目录跳转。不会加入翻译、OCR、截图、计算器、文件预览、网页搜索、云端功能或遥测。

## 致谢与许可

感谢 [Everything](https://www.voidtools.com/)、[Listary](https://www.listary.com/)、[WinShun](https://github.com/LingCore/WinShun)、[Lertaro](https://github.com/Lertaro/Lertaro) 和 [SpaceKnife](https://github.com/DuskXi/SpaceKnife) 带来的启发。

Popik 采用 [MIT 许可证](LICENSE)，允许商用、修改和再分发，请保留版权与许可声明。依赖的许可及署名见 [第三方声明](THIRD_PARTY_NOTICES.txt)。
