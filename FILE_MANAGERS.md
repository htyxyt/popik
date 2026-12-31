# 文件管理器与目录跳转

打开 **设置 → 文件管理器**，在列表中单独选择要跟随的管理器，点击“保存”。13 项默认开启，可用滚轮连续浏览，只在识别到相应窗口时读取路径，无需安装任何扩展。关闭某个管理器后，自动跟随和目录菜单都会跳过它。目录菜单默认用 Ctrl + G 打开，可在 **设置 → 操作设置 → 快捷键** 中更改。托盘菜单可以临时暂停自动跟随。

## 支持范围

**自动跟随**只需知道你最后停在哪个目录。**Ctrl + G** 还会尝试列出同一窗口里没有选中的标签。因此，切换标签后能自动跟随的管理器，手动菜单里也可能只显示当前目录。

下表适用于 Popik 0.7.6，测试环境为 Windows 10。自动跟随两列分别表示切换窗口、在同一窗口切换标签后，返回标准文件对话框能否进入对应的本地目录。切换不同管理器时，以最后使用的窗口为准。

| 文件管理器 | 自动跟随窗口 | 自动跟随标签 | Ctrl + G 后台标签 | 使用条件和限制 |
| --- | --- | --- | --- | --- |
| Arke | 支持 | 支持 | 直接列出 | 包括各窗口的文件夹标签和分栏 |
| Directory Opus | 支持 | 支持 | 直接列出 | 普通权限、标准安装时可补充两侧标签，否则仅列可读面板 |
| Pulse | 支持 | 支持 | 直接列出 | 依赖管理器刷新共享数据，仅固定但未打开的目录不显示 |
| Files | 支持 | 支持 | 访问后可补充 | 已验证水平标签栏，垂直布局未验证 |
| Explorer++ | 支持 | 支持 | 访问后可补充 | 关闭或重排标签后，可能要重新访问 |
| Q-Dir | 支持 | 支持 | 访问后可补充 | 保持地址栏可见，先选中目标窗格 |
| Total Commander 64 位 | 支持 | 支持 | 访问后可补充 | 可直接读取源面板和目标面板的当前目录 |
| Double Commander | 支持 | 支持 | 访问后可补充 | 开启标题栏显示当前目录，分别激活需要读取的面板 |
| FreeCommander XE | 支持 | 支持 | 仅当前目录 | 主窗口标题设为 `[path]` |
| XYplorer | 支持 | 支持 | 仅当前目录 | 保持默认标题或使用 `<path>` |
| xplorer² 64 位 | 支持 | 支持 | 仅当前目录 | 保持地址栏可见 |
| OneCommander | 支持 | 支持 | 仅当前目录 | 等待地址栏更新，虚拟主页没有本地路径 |
| Windows 文件资源管理器 | 支持 | 未验证 | 取决于系统 | 已验证 Windows 10 多窗口，Windows 11 原生标签页待验证 |

**访问后可补充**表示在 Popik 运行时先切到该标签，等地址栏更新后再离开。相同目录只列一次。遇到同名目录或自定义标签名时，Popik 可能无法核对路径。**仅当前目录**按窗口计算，打开多个窗口仍可列出多个目录。

Popik 不会模拟按键、切换你的标签或借用剪贴板来收集目录。想随时访问某个目录，也可以把它加入 Popik 收藏夹。

## 设置与路径来源

![文件管理器选项](assets/screenshots/managers.png)

![更多文件管理器选项](assets/screenshots/more-managers.png)

<details>
<summary>滚动到底部可查看 Q-Dir 与 Pulse</summary>

![列表末尾](assets/screenshots/managers-end.png)

</details>

| 管理器 | 路径来源及要求 |
| --- | --- |
| Windows 文件资源管理器 | 通过 Shell COM 匹配窗口句柄，优先使用[当前文件夹视图](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishellbrowser-queryactiveshellview)。无法判断活动标签且候选不唯一时跳过。 |
| Arke | 按[官方集成协议](https://github.com/Koimsurai/Arke/blob/main/docs/integration.md)读取 state，关闭选中文件列表。自动跳转取对应窗口的活动标签和活动分栏。Ctrl + G 展开各窗口里的全部标签与分栏。消息不可用时，仅对已确认路径的本机标准安装尝试 Arke 自带的命令行接口。 |
| Total Commander 64 位 | 使用[窗口消息](https://www.ghisler.ch/wiki/index.php?title=List_of_changes_%28version_7.56a_-_8.0%29)的 GW 请求读取当前源面板路径（SP）。Ctrl + G 还会请求目标面板路径（TP）。 |
| Directory Opus | 单面板直接读取，多面板优先根据焦点确定活动面板。焦点不明确时，如果窗口标题只匹配一个可见面板的目录名，就使用该面板的完整路径。如果面板以本地化名称显示系统用户目录，Popik 会向 Windows 查询实际路径，遇到同名目录则跳过。Ctrl + G 先列出可读面板，再通过管理器自带的 [DOpusRT 查询接口](https://docs.dopus.com/doku.php?id=reference:dopusrt_reference:retrieving_file_and_folder_information) 补充其他标签页。仅对普通权限下已确认的标准安装使用该接口，路径通过本地内存管道返回。自定义布局可在[标题选项](https://docs.dopus.com/doku.php?id=preferences:preferences_categories:file_displays:title_bar)中将 Custom title 设为 `%P` 作为备用来源。 |
| Explorer++ | 优先读取可见地址栏。可在 [Options → Window](https://explorerplusplus.readthedocs.io/en/latest/menus/tools/options/window.html) 打开 Show full path in title bar，关闭标题中的用户名和权限标记，作为备用来源。 |
| xplorer² 64 位 | 保持[地址栏](https://www.zabkat.com/newhelp.htm)可见。只读取可见地址控件里的唯一可识别本地路径。正在编辑但尚未提交的地址可能无法正确反映当前目录。 |
| Files | 通过 Windows UI Automation 读取[导航工具栏](https://github.com/files-community/Files/blob/main/src/Files.App/UserControls/NavigationToolbar.xaml)中的 `CurrentPathGet`。有多个路径控件时，自动跳转要求能确定唯一可见的路径控件。 |
| OneCommander | 使用[作者的自动化示例](https://github.com/m1l/AutomationTest/blob/main/OCInteractionTest/OCInteractionTest/MainWindow.xaml.cs)中的 `CurrentPathGet` 读取活动面板路径。 |
| FreeCommander XE | [工具 → 设置 → 查看 → 常规](https://freecommander.com/fchelpxe/en/SettingsView.html)中将主窗口标题 Main window title 设置为 `[path]`，确定后切换一次面板以刷新标题。 |
| XYplorer | 使用[默认标题模板](https://www.xyplorer.com/download/XYplorer64Help.pdf)或将标题设为 `<path>`。不运行管理器脚本。 |
| Double Commander | 在[设置](https://doublecmd.github.io/doc/en/configuration.html)的 Configuration → Options → Miscellaneous 中开启 Show current directory in the main window title bar。只识别含活动目录绝对路径的标准标题。 |
| Q-Dir | 保持各窗格地址栏可见。在需要的窗格内单击文件列表或用 Tab 切换，然后切回系统对话框。记录焦点所在的窗格，切换标签导致文件视图重建时重新读取地址栏。Ctrl + G 可列出可读的可见窗格。 |
| Pulse | 读取 [Pulse v1 的当前目录共享数据](https://github.com/jimmgreen/pulse/blob/v1.0.64/src/common/picker_places_snapshot.h)和[来源窗口标识](https://github.com/jimmgreen/pulse/blob/v1.0.64/src/common/picker_selection_shared.h)。要求活动标签指向本地目录。自动跟随跳过设置页、过期或其他窗口的数据。Ctrl + G 额外读取同一发布进程中标记为打开的目录，跳过仅固定的条目。 |

### 标签页与活动路径

**自动跟随**　在同一标签进入文件夹或返回上级，切换标签、分栏或管理器，再切回标准文件对话框。Popik 会在短时间内复查活动路径。快速连续切换时，之前的请求会失效。读取失败、活动面板不明确或最近的管理器已禁用时，自动导航会跳过，保留对话框当前目录。浏览管理器时不会把焦点移回对话框。

**手动选择**　在对话框中按 `Ctrl + G`，每行显示来源和路径，不显示编号。单击目录即可跳转，也可以用上下方向键选中后按 `Enter`。不同管理器并行读取，每批按窗口前后顺序排列，重复目录合并。先显示可用目录和收藏，稍后返回的标签页追加到末尾，不改变已有项目的顺序。响应超时的来源可能缺项。按 Esc 先关闭菜单，再按一次可取消文件对话框。

对于只提供短名称的标签，Popik 会将活动路径与标签标识临时关联。再次列出时核对进程、窗口、标签标识、名称和选中状态。记录仅用于手动列表，最多在内存中保存 128 条，30 分钟后失效，退出时清空。

### 多栏与兼容性

已分别用真实管理器窗口与标准“打开”“另存为”对话框验证。Q-Dir 12.92 测试四个不同目录，Arke、Directory Opus、FreeCommander XE、Double Commander 测试两个不同目录。后两项需要先启用完整路径标题。其他管理器已验证普通目录，尚未逐一覆盖所有分栏布局。Pulse 在切换目录后需要先发布新状态，如已启用管理器自身的自动跳转，建议只保留一处自动跟随。

Files 与 OneCommander 自动跟随时读取指定窗口、指定进程中的 CurrentPathGet 控件。自动跟随时，若提供多个控件，只有其中一个可见才会使用。手动列表可以展示多个路径。超时或活动路径有歧义时跳过自动导航。

标题和控件读取受版本、主题、布局和自定义格式影响。回收站、搜索视图、压缩包、FTP、权限隔离窗口等不保证可用。可先在管理器中进入真实的本地目录，再打开系统文件对话框测试。若某项读不到目录，关闭该项即可继续使用其他来源和文件搜索。

## 跟随规则

“文件管理器”控制可用的目录来源。“屏蔽应用”按打开对话框的应用程序完整路径匹配。列出的应用保留初始目录，切回时也不自动跳转。手动选择目录和伴随搜索仍可用。应用升级或移动后若 EXE 路径变化，请重新添加。

1. 在文件管理器里进入目录 A。切换到 Word、记事本等应用，打开标准文件对话框。Popik 尝试跳转到 A。
2. 保持对话框打开，在原标签进入目录 B，或在另一个管理器中打开 B，再切回原对话框。Popik 尝试跳到 B。
3. 在对话框中手动选目录后，只切到普通应用再回来，不会反复覆盖手动选择。
4. 在对话框按 `Ctrl + G` 可手动选择某个管理器窗口的目录或收藏文件夹。它只导航，不提交文件。

## 开发边界

[src/providers](src/providers/mod.rs) 中每个适配器负责识别来源、读取活动路径和提供可选目录。注册表描述窗口类、进程、读取函数、说明和开关。新增来源时实现内部读取函数、添加配置开关和双语说明，测试禁用、超时、歧义路径和多窗口切换。Windows 对话框检测、去重和导航统一由 [src/jump](src/jump/mod.rs) 处理。适配器随主程序编译，运行时不扫描外部代码。

[返回项目首页](README.md)
