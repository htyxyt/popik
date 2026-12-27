# 文件管理器与目录跳转

打开 **设置 → 文件管理器**，在列表中单独选择要跟随的管理器，点击“保存”。11 项默认开启，可用滚轮或底部箭头翻页，只在识别到相应窗口时读取路径，无需安装任何扩展。关闭某个管理器后，自动跟随和 Ctrl + G 都会跳过它。托盘菜单可以临时暂停自动跟随。

![文件管理器选项](assets/screenshots/managers.png)

![更多文件管理器选项](assets/screenshots/more-managers.png)

## 支持范围

| 管理器 | 路径来源及要求 |
| --- | --- |
| Windows 文件资源管理器 | 通过 Shell COM 匹配窗口句柄，优先使用[当前文件夹视图](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishellbrowser-queryactiveshellview)。无法判断活动标签且候选不唯一时跳过。 |
| Arke | 按[官方集成协议](https://github.com/Koimsurai/Arke/blob/main/docs/integration.md)读取 state，关闭选中文件列表。只取对应窗口里唯一的活动标签及活动分栏。消息不可用时，仅对已确认路径的本机标准安装尝试 Arke 自带的命令行接口。 |
| Total Commander 64 位 | 使用[窗口消息](https://www.ghisler.ch/wiki/index.php?title=List_of_changes_%28version_7.56a_-_8.0%29)的 GW 请求和 SP 命令，读取当前源面板的 Unicode 路径。 |
| Directory Opus | 在[窗口标题选项](https://docs.dopus.com/doku.php?id=preferences:preferences_categories:file_displays:title_bar)中开启 Custom title，内容仅填 `%P`，表示源文件夹的完整路径。 |
| Explorer++ | 在 [Options → Window](https://explorerplusplus.readthedocs.io/en/latest/menus/tools/options/window.html) 打开 Show full path in title bar，关闭标题中的用户名和权限标记。接受“完整路径 - Explorer++”格式。 |
| xplorer² 64 位 | 保持[地址栏](https://www.zabkat.com/newhelp.htm)可见。只读取可见地址控件里的唯一可识别本地路径。正在编辑但尚未提交的地址可能无法正确反映当前目录。 |
| Files | 通过 Windows UI Automation 读取[导航工具栏](https://github.com/files-community/Files/blob/main/src/Files.App/UserControls/NavigationToolbar.xaml)中的 `CurrentPathGet`。分栏情况下如果有多个路径控件，请先用单栏。 |
| OneCommander | 使用[作者的自动化示例](https://github.com/m1l/AutomationTest/blob/main/OCInteractionTest/OCInteractionTest/MainWindow.xaml.cs)中的 `CurrentPathGet` 读取活动面板路径。 |
| FreeCommander XE | [工具 → 设置 → 视图](https://freecommander.com/fchelpxe/en/SettingsView.html)中将主窗口标题 Main window title 设置为 `[path]`，显示活动面板完整路径。 |
| XYplorer | 使用[默认标题模板](https://www.xyplorer.com/download/XYplorer64Help.pdf)或将标题设为 `<path>`。不运行管理器脚本。 |
| Double Commander | 在[设置](https://doublecmd.github.io/doc/en/configuration.html)中开启 Show current directory in the main window title bar。只识别含活动目录绝对路径的标准标题。 |

新增的五项待实机验证。Files 与 OneCommander 只读取指定窗口、指定进程中的唯一目标控件，不改写地址。超时或结果有歧义时跳过本次导航。

标题和控件读取受版本、主题、布局和自定义格式影响。回收站、搜索视图、压缩包、FTP、权限隔离窗口等不保证可用。可先在管理器中进入真实的本地目录，再打开系统文件对话框测试。若某项读不到目录，关闭该项即可继续使用其他来源和文件搜索。

## 跟随规则

1. 在文件管理器里进入目录 A。切换到 Word、记事本等应用，打开标准文件对话框。Popik 尝试跳转到 A。
2. 保持对话框打开，回到管理器进入目录 B，再切回原对话框。Popik 尝试跳到 B。
3. 在对话框中手动选目录后，只切到普通应用再回来，不会反复覆盖手动选择。
4. 在对话框按 `Ctrl + G` 可手动选择某个管理器窗口的目录或收藏文件夹。它只导航，不提交文件。

## 开发边界

[src/providers](src/providers/mod.rs) 中每个适配器只负责识别来源和读取活动路径。注册表描述窗口类、进程、读取函数、说明和开关。新增来源时实现内部读取函数、添加配置开关和双语说明，测试禁用、超时、歧义路径和多窗口切换。Windows 对话框检测、去重和导航统一由 [src/jump](src/jump/mod.rs) 处理。适配器随主程序编译，运行时不扫描外部代码。

[返回项目首页](README.md)
