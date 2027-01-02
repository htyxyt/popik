//! Compiled UI resources. File names, queries and third-party labels never enter the catalog.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    ZhCn,
    En,
}
impl Language {
    pub const ALL: &'static [Self] = &[Self::ZhCn, Self::En];

    pub fn native_name(self) -> &'static str {
        match self {
            Self::ZhCn => "简体中文",
            Self::En => "English",
        }
    }
}
thread_local! {static LANGUAGE:std::cell::Cell<Language>=const {std::cell::Cell::new(Language::ZhCn)};}
pub fn set(language: Language) {
    LANGUAGE.set(language);
}
pub fn current() -> Language {
    LANGUAGE.get()
}

macro_rules! catalog {
    ($($id:ident => $zh:literal, $en:literal;)*) => {
        #[derive(Clone,Copy)]
        pub enum Msg { $($id,)* }
        impl Msg {
            pub fn text(self)->&'static str {
                match current() {
                    Language::ZhCn=>match self {$(Self::$id=>$zh,)*},
                    Language::En=>match self {$(Self::$id=>$en,)*},
                }
            }
        }
        #[test]
        fn complete_catalog(){
            for &language in Language::ALL {
                set(language);
                assert!(!language.native_name().is_empty());
                $(assert!(!Msg::$id.text().trim().is_empty());)*
            }
            set(Language::ZhCn);
        }
    }
}
catalog! {
    About => "关于", "About";
    Slogan => "一唤即现，一选即达。", "Pop it up. Pick a file.";
    NameStory => "Popik 取自 pop（弹出）和 pick（挑选）。", "Popik takes its name from “pop” and “pick”.";
    Introduction => "随时搜文件，在打开或另存为时直达目标目录。", "Find files and jump to folders in Open and Save As.";
    Repository => "项目地址", "Project repository";
    OpenProject => "在默认浏览器中打开", "Open in default browser";
    BrowserError => "无法打开默认浏览器，请复制项目地址后手动打开。", "Could not launch the default browser. Copy the URL and open it manually.";
    LicenseNotices => "许可证与第三方声明", "License and third-party notices";
    ShowLicenses => "查看许可", "View licenses";
    GuideHint => "离线阅读搜索示例、快捷键和常见问题。", "Search examples, shortcuts and FAQs in Chinese.";
    ReadGuide => "离线阅读", "Read offline";
    GuideError => "无法打开使用说明书。请检查程序文件或稍后重试。", "Could not open the user guide. Check the executable or try again later.";
    LicenseError => "无法打开许可窗口。请检查程序文件或稍后重试。", "Could not open the license viewer. Check the executable or try again later.";
    CopyProject => "复制地址", "Copy URL";
    ProjectCopied => "已复制", "Copied";
    Settings => "设置", "Settings";
    FullPath => "需要完整路径", "Use an absolute path";
    FavoriteExists => "已在 Popik 收藏夹中", "Already in Popik favorites";
    PickFolder => "请选择完整目录", "Choose an absolute folder path";
    EnableFolder => "该目录已在列表中，可直接打开它的开关", "This folder is listed already. Turn it on to include it.";
    DuplicateFolder => "目录已添加", "Folder already added";
    PickerError => "无法打开选择器", "Could not open the picker";
    AppPickerError => "无法打开程序选择器", "Could not open the application picker";
    UpdateMode => "更新方式", "Update mode";
    UpdateTime => "更新时间", "Update time";
    Manual => "仅手动", "Manual";
    Interval => "按间隔", "Interval";
    DailyTime => "每天", "Daily";
    SaveScopeFirst => "请先保存目录范围，再更新此目录。", "Save the folder list before updating this folder.";
    EnableFirst => "请先启用此目录并保存。", "Enable this folder and save first.";
    WaitScan => "索引处理完成后可更新此目录。", "Wait for indexing to finish before refreshing.";
    UnitMinutes => "分钟", "Minutes";
    UnitHours => "小时", "Hours";
    UnitDays => "天", "Days";
    IntervalUnit => "间隔单位", "Interval unit";
    IntervalHint => "间隔可输入 1 分钟至 7 天，保存后生效。", "Set an interval from 1 minute to 7 days and save to apply.";
    ScanOne => "立即更新此目录", "Update this folder now";
    StarError => "收藏保存失败，请检查配置目录权限", "Could not save favorites. Check folder permissions.";
    Behavior => "显示行为", "Window options";
    StartPosition => "主搜索窗口位置", "Main search position";
    Centered => "居中显示", "Center on screen";
    CenteredHint => "在鼠标所在屏幕的工作区中央唤起", "Open in the center of the display under the pointer";
    Remember => "记住上次拖动的位置", "Remember where I moved the window";
    RememberHint => "两种主窗口分别记录，伴随搜索始终跟随文件对话框", "Stored per layout. Companion search stays with its dialog.";
    FileBehavior => "文件列表的默认行为", "Default file list behavior";
    AutoHide => "失焦收起", "Hide on focus loss";
    AutoHideHint => "切换应用或打开结果后自动收起", "Hide after switching apps or opening a result";
    KeepOpen => "保持打开", "Keep open";
    KeepOpenHint => "打开结果后仍保留列表，其他窗口可以覆盖它", "Keep results visible and allow other windows to cover them";
    TogglePin => "切换临时置顶", "Toggle always on top";
    Pin => "始终置顶", "Always on top";
    PinHint => "保持打开并显示在其他普通窗口上方", "Keep the file list open above ordinary windows";
    PositionError => "无法保存窗口位置", "Could not save the window position";
    Layout => "窗口布局", "Layout";
    Keys => "快捷键", "Shortcuts";
    Commands => "快捷指令", "Commands";
    Index => "文件索引", "File index";
    SearchDisplay => "启动与显示", "Startup and display";
    DisableFullscreen => "在全屏和游戏中禁用", "Disable in fullscreen apps and games";
    FullscreenHint => "前台窗口占满屏幕时，暂时让出主搜索快捷键。", "Release the search shortcut while an app fills the screen.";
    Startup => "开机启动", "Start with Windows";
    StartupHint => "在当前用户的启动文件夹创建快捷方式，登录后在托盘运行。", "Add a shortcut to your Startup folder and start in the tray at sign-in.";
    StartupError => "无法更改开机启动，请检查启动文件夹权限或同名快捷方式。", "Check Startup folder permissions or an existing Popik.lnk.";
    StartupRollback => "保存失败，请检查启动文件夹中的 Popik.lnk。", "Save failed. Check Popik.lnk in your Startup folder.";
    Guide => "使用说明书", "User guide (Chinese)";
    CategoryHint => "输入搜索词后，在搜索框下方显示应用、文本、代码、图片等分类。", "Show filters such as Apps, Text, Code and Images below the search box as you type.";
    ShowCategories => "显示分类栏", "Show categories";
    AllTypes => "全部", "All";
    Apps => "应用", "Apps";
    OfficeDocuments => "办公文档", "Office docs";
    Text => "文本", "Text";
    Code => "代码", "Code";
    Images => "图片", "Images";
    Audio => "音频", "Audio";
    Video => "视频", "Video";
    Archives => "压缩包", "Archives";
    PriorityTab => "优先级", "Priority";
    FilterTab => "过滤", "Filters";
    EnableFilters => "启用过滤", "Enable filters";
    FilterScope => "仅隐藏匹配的文件，不影响文件夹和索引。", "Hide matching files. Folders and indexing are unaffected.";
    FiltersOff => "过滤已暂停。保存后保留本页规则，暂不应用。", "Filters paused. Your rules will be kept.";
    OfficeLocks => "Office 临时锁文件", "Office lock files";
    OfficeLocksHint => "如 ~$报告.docx、~$预算.xlsx", "e.g. ~$Report.docx, ~$Budget.xlsx";
    Downloads => "未完成的下载", "Incomplete downloads";
    DownloadTypes => ".crdownload、.part、.download、.aria2", ".crdownload, .part, .download, .aria2";
    ExtensionFilter => "文件后缀", "File extensions";
    KeywordFilter => "文件名关键词", "Filename keywords";
    RegexFilter => "正则表达式", "Regular expressions";
    RegexHint => "匹配文件名，区分大小写。用 (?i) 忽略大小写。", "Match filenames. Add (?i) to ignore case.";
    RegexInput => "每次输入一条表达式。只匹配文件名，默认区分大小写。", "One pattern per rule. Matching is case-sensitive by default.";
    RegexExample => "例如，(?i)^报告[0-9]+\\.pdf$ 匹配 报告12.PDF，保留 报告草稿.pdf。", "Example: (?i)^report[0-9]+\\.pdf$ matches Report12.PDF but keeps ReportDraft.pdf.";
    RegexSyntax => "正则表达式无效。请检查括号和转义，不支持环视或反向引用。", "Invalid pattern. Check brackets and escapes. Look-around and backreferences are unsupported.";
    RegexEmpty => "表达式能匹配空字符串，可能隐藏所有文件。请增加匹配条件。", "This pattern matches empty text and could hide every file. Make it more specific.";
    RegexLarge => "表达式过于复杂，请缩小重复次数或简化表达式。", "Pattern too complex. Reduce repetitions or simplify it.";
    ExtensionsHint => "只匹配最后一个后缀，如 tmp、bak", "Match the last extension, e.g. tmp or bak";
    KeywordsHint => "文件名包含关键词时隐藏，如“副本”", "Hide names containing a word, e.g. copy";
    NewFilter => "添加过滤规则", "Add filter";
    AddFilter => "+  添加", "+  Add";
    FilterEmpty => "尚未添加规则", "No rules yet";
    ExtensionInput => "可批量输入，如 tmp, .bak, *.log，用逗号或空格分隔。", "Separate entries with commas or spaces, e.g. tmp, .bak, *.log";
    KeywordInput => "每次输入一个词或短语，保留中间的空格。", "Enter one word or phrase. Internal spaces are kept.";
    ExtensionExample => "例如，添加 tmp 会隐藏 记录.tmp，保留 记录.tmp.txt。", "Adding tmp hides notes.tmp but keeps notes.tmp.txt.";
    KeywordExample => "例如，添加“草稿”会隐藏 报告草稿.docx。只检查文件名，不检查所在目录。", "Draft matches Report Draft.docx. Parent folders are ignored.";
    ExtensionInvalid => "请输入有效后缀，例如 tmp 或 .bak。请勿输入路径或多段后缀。", "Enter a final extension such as tmp or .bak, without a path.";
    KeywordInvalid => "请输入文件名中可能出现的文字，不支持路径和通配符。", "Enter part of a filename, without a path or wildcards.";
    FilterDuplicate => "规则已存在或输入有重复，请修改后再确认。", "Duplicate rule. Remove the duplicate and try again.";
    SearchMinimum => "最小文件大小", "Minimum file size";
    Priorities => "路径优先级", "Path priorities";
    RankHigh => "高", "High";
    RankNormal => "正常", "Normal";
    RankLow => "低", "Low";
    RankHide => "隐藏", "Hide";
    PriorityHint => "拖动规则到其他分组即可换级。更具体的路径优先，隐藏项仍在索引中。", "Drag rules between groups. More specific paths win. Hidden items stay indexed.";
    PriorityKeys => "←→ 换级", "←→ Move";
    RuleFile => "+  添加文件", "+  Add file";
    NoMinimum => "不限", "Any size";
    MinimumHint => "也过滤快捷方式。输入 size:any 可临时取消下限。", "Includes shortcuts. Use size:any to ignore the limit.";
    Favorites => "收藏夹", "Favorites";
    Exceptions => "屏蔽应用", "Excluded apps";
    ExceptionHint => "仅屏蔽以下应用的自动跳转，伴随搜索和目录菜单仍可用。", "Skip automatic navigation in these apps. Companion search and the folder menu stay available.";
    NoExceptions => "尚未添加应用", "No apps added";
    AimTip => "拖动下方的准星到应用窗口，或选择程序文件。", "Drag the crosshair onto an app window or choose an executable.";
    Aim => "拖到应用窗口", "Drag to window";
    ChooseExe => "选择 EXE 文件…", "Choose EXE…";
    AimError => "无法识别此窗口，请选择应用的 EXE 文件。", "Could not identify this window. Choose its EXE file.";
    DuplicateApp => "此应用已在例外列表中。", "This app is already on the list.";
    Managers => "文件管理器", "File managers";
    KeywordRule => "指令请用 1–32 个字母、数字、汉字、短横线或下划线", "Use 1–32 letters, numbers, Chinese characters, hyphens or underscores";
    ExeRequired => "请先选择一个 .exe 程序", "Choose an .exe file first";
    CommandExists => "指令名称已被使用，请换一个名称。", "This name is taken. Choose another.";
    CommandMissing => "找不到本地程序，请重新选择 EXE 文件。", "Local app unavailable. Choose its EXE file again.";
    LinkUnsupported => "仅支持指向本地 EXE 且不带参数的快捷方式，请直接选择程序。", "Choose an EXE directly. Shortcuts must point to a local EXE without arguments.";
    Calculator => "计算器", "Calculator";
    Notepad => "记事本", "Notepad";
    TaskManager => "任务管理器", "Task Manager";
    SnipTool => "截图工具", "Snipping Tool";
    AppHint => "选择本地 EXE，或将准星拖到已打开的应用窗口。", "Choose a local EXE or drag the crosshair onto an open app.";
    NameHint => "设置一个好记的短名称，例如 jsq 或 计算器。", "Choose a short name, such as calc.";
    NoApp => "尚未选择程序", "No application selected";
    Cmd => "命令提示符", "Command Prompt";
    Star => "收藏", "Favorite";
    Auto => "自动", "Automatic";
    ToggleSearch => "唤起或收起搜索", "Show or hide search";
    Locate => "打开所在文件夹", "Open containing folder";
    ToggleStar => "收藏或取消收藏", "Toggle favorite";
    EnterFolder => "进入文件夹", "Open folder";
    EnterFile => "打开", "Open";
    LocateItem => "打开所在文件夹", "Open containing folder";
    ResultMenu => "右键菜单", "Context menu";
    MenuHint => "拖动操作可分区或排序。置顶最多 4 项，超出时末项移入主菜单。", "Drag to move or reorder. A fifth pin moves the last one to the list.";
    QuickBar => "常用置顶", "Pinned";
    MenuList => "主菜单", "Main menu";
    SampleFile => "从文件补充…", "From file…";
    SampleDir => "从文件夹补充…", "From folder…";
    SampleTip => "正在读取 Windows 菜单…", "Reading Windows commands…";
    NativeTip => "可将命令拖到左侧。实际菜单随文件类型变化。", "Drag commands to the left. Availability depends on the selected item.";
    SampleHelp => "读取其他类型的菜单命令，不会打开或修改所选项目。", "Add commands for another type without opening or modifying the item.";
    DropHere => "拖到这里", "Drop here";
    SampleFolder => "文件夹", "Folder";
    Jump => "跳转到目录", "Jump to folder";
    LoadingFolders => "正在读取目录…", "Reading folders…";
    NoFolders => "没有可用目录，请打开文件管理器或收藏文件夹", "Open a file manager or add a favorite folder first";
    MoreOptions => "更多选项", "More options";
    NoShell => "此项没有可用的 Windows 菜单", "Windows menu unavailable for this item";
    ShortPaste => "粘贴", "Paste";
    ShortFolder => "定位", "Locate";
    ShortUnstar => "取消收藏", "Unfavorite";
    Cut => "剪切", "Cut";
    Copy => "复制", "Copy";
    PasteFolder => "粘贴到此文件夹", "Paste into this folder";
    PasteParent => "粘贴到所在文件夹", "Paste into containing folder";
    Failure => "操作未完成", "Could not complete the action";
    DeleteTitle => "删除此项目？", "Delete this item?";
    PathCopied => "路径已复制", "Path copied";
    StarAdded => "已加入收藏夹", "Added to favorites";
    StarRemoved => "已取消收藏", "Removed from favorites";
    ActionError => "请检查路径、剪贴板内容及访问权限。", "Check the path, clipboard contents and access permissions.";
    RenameError => "无法重命名，请检查文件名及访问权限。", "Could not rename the item. Check its name and permissions.";
    OpenError => "无法打开此项目，请检查路径或刷新索引。", "Could not open this item. Check the path or refresh the index.";
    Delete => "删除", "Delete";
    Properties => "属性", "Properties";
    Rename => "重命名", "Rename";
    CopyPath => "复制路径", "Copy path";
    KeyRule => "请使用 Ctrl 或 Alt 组合键，或 F1–F11", "Use Ctrl or Alt with a key, or F1–F11";
    Reserved => "该组合用于系统或文本编辑，请换一个", "Reserved for Windows or text editing";
    KeyUsed => "这个快捷键已分配给其他操作", "Shortcut already in use";
    Unstar => "取消 Popik 收藏", "Remove from Popik favorites";
    AddStar => "添加到 Popik 收藏夹", "Add to Popik favorites";
    GlobalKeyError => "全局快捷键已被占用或不受支持，请重新设置", "Global shortcut unavailable. Choose another one.";
    SaveError => "保存失败，请检查配置目录权限", "Could not save settings. Check folder permissions.";
    ScopePending => "范围有未保存的修改。点击“保存”将自动重建索引。", "Save the new folder list to rebuild the index.";
    Checking => "正在核对文件变化", "Checking for changes";
    Building => "正在建立索引", "Building index";
    SavingIndex => "索引可用，正在保存", "Index ready, saving";
    CacheError => "缓存写入失败，当前仍可搜索", "Cache write failed. Search is available.";
    Partial => "部分目录需手动刷新或不可用", "Some folders unavailable";
    Restored => "已恢复索引缓存", "Index restored";
    Ready => "索引已就绪", "Index ready";
    Included => "收录目录", "Included";
    Excluded => "索引排除", "Excluded";
    EmptyExclude => "尚未排除目录", "No excluded folders";
    EmptyIndex => "尚未添加目录", "No folders added";
    ExclusionTip => "可排除临时文件、备份等不需要搜索的目录", "Exclude folders such as backups and temporary files.";
    AddFolderTip => "点击左下角的“添加目录”选择文件夹", "Choose Add folder below to start.";
    ManualFallback => "手动 · 未监听", "Manual · no watch";
    Remove => "移除", "Remove";
    ScopeSave => "保存后将按新范围重建索引。", "Save to rebuild the index with the new folders.";
    ExcludeTip => "排除规则优先，对所选文件夹和全部子项生效。", "Exclusions apply to the entire folder and take priority.";
    PlanTip => "点击刷新图标立即更新该目录。外接盘建议手动或定时更新。", "Refresh scans one folder now. Use manual or timed updates on external drives.";
    Windows => "界面显示", "Appearance";
    SearchNavigation => "索引搜索", "Index & search";
    ActionsGroup => "操作设置", "Actions";
    Results => "搜索结果", "Search results";
    Unsaved => "未保存", "Unsaved";
    WillRebuild => "范围已变，保存后重建索引", "Save to rebuild index";
    FindSettings => "查找设置", "Find settings";
    FindTip => "输入设置名称或关键词，按 ↑ ↓ 选择，Enter 跳转，Esc 返回。", "Search by name or keyword. Use ↑ ↓ to select, Enter to open and Esc to return.";
    NoSetting => "找不到相关设置，请换一个关键词", "No matching settings. Try another keyword.";
    Language => "界面语言", "Language";
    RestoreRules => "重置规则", "Reset rules";
    CompanionOff => "已关闭，仍可预选下次启用时的布局", "Off. Choose a layout for next time.";
    Version => "版本  ", "Version  ";
    PreviewVersion => "试用版  ", "Preview  ";
    NewCommand => "添加快捷指令", "Add command";
    EditCommand => "编辑快捷指令", "Edit command";
    CommandName => "指令名称", "Command name";
    Program => "启动程序", "Application";
    Browse => "选择程序", "Browse";
    Back => "返回", "Back";
    Confirm => "确认", "Confirm";
    ConfirmTip => "确认后，点击设置页的“保存”使改动生效。", "Confirm, then save your settings to apply the changes.";
    MenuKeys => "空格换区   Ctrl + ↑ ↓ 排序", "Space moves · Ctrl + ↑ ↓ reorders";
    WindowKeys => "↑ ↓ 选择窗口    ← → 切换布局    空格开关伴随搜索", "↑ ↓ Select window    ← → Change layout    Space Toggle companion";
    SelectKeys => "↑ ↓ 选择    空格确认", "↑ ↓ Select    Space Apply";
    Enabled => "已启用", "Enabled";
    TraySearch => "打开搜索", "Open search";
    TrayQuit => "退出 Popik", "Quit Popik";
    TrayChecking => "核对中", "Checking";
    TrayIndexing => "收录中", "Indexing";
    TraySaving => "保存中", "Saving";
    TrayCacheError => "缓存写入失败", "Save failed";
    TrayPartial => "部分不可用", "Partial";
    TrayReady => "就绪", "Ready";
    AutoJumpGroup => "自动跳转", "Auto jump";
    DialogScope => "文件对话框内", "In file dialogs";
    JumpMenu => "打开目录菜单", "Show folder menu";
    ShowSettings => "打开设置", "Open settings";
    ShowResultMenu => "打开结果菜单", "Show result menu";
    JumpKeyError => "目录菜单快捷键已被占用或不受支持，请重新设置", "Folder menu shortcut unavailable. Choose another one.";
    SelectResults => "选择上一个或下一个结果", "Previous or next result";
    PageResults => "上下翻页", "Page through results";
    EdgeResults => "首个或末个结果", "First or last result";
    EditEdges => "移到搜索词开头或末尾", "Start or end of query";
    OpenSelected => "打开所选项", "Open selected item";
    HideSearch => "收起主搜索", "Hide main search";
    CycleCategories => "下一分类 / 上一分类", "Next / previous category";
    FixedMenu => "打开结果菜单（→ 需光标在末尾且无选区）", "Result menu (→ at end, no selection)";
    KeyTip => "点击按键录制新组合，Esc 取消。向下滚动查看固定按键。", "Click a shortcut to record. Esc cancels. Fixed keys are listed below.";
    CommandTip => "在主搜索框输入完整指令，按 Enter 启动对应程序。", "Type the full command in main search and press Enter to launch the app.";
    Paused => "自动跳转已暂停，可在托盘菜单恢复。", "Auto jump paused. Resume from the tray.";
    Companion => "伴随搜索", "Companion";
    MainSearch => "主搜索窗口", "Main search";
    AttachTip => "跟随系统文件对话框", "Follow system file dialogs";
    WakeTip => "快捷键或托盘唤起", "Open by shortcut or tray";
    Quick => "快捷搜索框", "Search bar";
    QuickTip => "输入时展开，清空后收起", "Expands as you type";
    List => "文件列表", "File list";
    ListTip => "留空显示收藏，搜索后可排序", "Favorites first, then sortable results";
    Bottom => "底部搜索框", "Bottom bar";
    BottomTip => "在对话框下方展开", "Expands below the dialog";
    Side => "侧边文件列表", "Side panel";
    SideTip => "留空显示收藏，跟随对话框高度", "Favorites first, fits the dialog";
    Working => "处理中…", "Working…";
    Rebuild => "强制重建", "Force rebuild";
    Folders => "文件夹", "Folders";
    Files => "文件", "Files";
    ShowWindows => "显示 Windows 收藏", "Windows favorites";
    CommandEmpty => "点击“添加指令”绑定一个程序", "Choose Add command to link an application.";
    StarEmpty => "点击左下角按钮，或在搜索结果上点击星标添加收藏", "Add a favorite below or click the star on a search result.";
    Global => "全局", "Global";
    InSearch => "搜索窗口内", "In search";
    Record => "请按组合键…", "Press keys…";
    Edit => "编辑", "Edit";
    Explorer => "Windows 资源管理器", "Windows Explorer";
    BuiltIn => "读取活动窗口和标签页", "Use the active window and tab";
    ManagerTip => "选择要跟随的文件管理器，关闭后也会从目录菜单中隐藏。", "Choose which file managers to follow and show in the folder menu.";
    ArkePath => "读取活动标签页和当前分栏", "Use the active tab and pane";
    SourcePanel => "跟随当前源面板", "Use the source panel";
    OpusPath => "读取活动文件面板，或使用 %P 标题", "Read the active file display or the %P title";
    TitlePath => "读取地址栏或完整路径标题", "Read the address bar or full path title";
    ManagerAutomation => "通过系统辅助功能读取活动目录", "Read the active folder via Windows UI Automation";
    FreeCommanderPath => "在“视图”中将主窗口标题设为 [path]", "Set the main window title to [path] in View";
    XYplorerPath => "使用默认标题或将标题设为 <path>", "Use the default window title or set it to <path>";
    ActivePane => "读取当前活动窗格的地址栏", "Use the active pane’s address bar";
    SelectAgain => "结果已更新，请用 ↑ ↓ 重新选择", "Results changed. Use ↑ ↓ to select again.";
    PulsePath => "读取活动窗口发布的当前目录", "Read the active window’s current folder";
    DoubleCommanderPath => "在标题栏中显示当前目录", "Show the current directory in the window title bar";
    ComboPath => "需显示地址栏", "Keep the address bar visible";
    IndexWait => "正在建立文件索引，完成后将自动搜索", "Indexing files… Search will start automatically.";
    PlusCommand => "+  添加指令", "+  Add command";
    PlusExclude => "+  排除目录", "+  Exclude folder";
    PlusFolder => "+  添加目录", "+  Add folder";
    PlusFile => "+  收藏文件", "+  Favorite file";
    PlusStar => "+  收藏文件夹", "+  Favorite folder";
    Restore => "恢复默认", "Defaults";
    Cancel => "取消", "Cancel";
    Save => "保存", "Save";
    Manage => "管理收藏", "Manage";
    Name => "名称", "Name";
    Parent => "所在文件夹", "Folder";
    Modified => "修改时间", "Date modified";
    Size => "大小", "Size";
    JumpParent => "跳到父目录", "Go to parent";
    Location => "打开所在位置", "Open location";
    Finding => "正在查找…", "Searching…";
    Expanding => "正在补充索引，已有内容可搜索", "Indexing more files · Search available";
    NoMatch => "没有匹配项，试试更短的关键词", "No results. Try a shorter query.";
    WindowsError => "Windows 收藏读取失败", "Could not load Windows favorites";
    Searching => "搜索中", "Searching";
    DialogError => "未完成，请检查对话框", "Check the dialog";
    Pending => "正在处理…", "Working…";
    Submit => "Enter  在当前应用打开", "Enter  Open in app";
    GoParent => "Enter  跳到所在目录", "Enter  Go to folder";
    GoInside => "Enter  进入文件夹", "Enter  Open folder";
    ExplorerShort => "资源管理器", "Explorer";
}

// Keep static, NUL-terminated resources for both windows and windows-sys.
macro_rules! localized {
    ($zh:expr,$en:expr) => {
        match crate::i18n::current() {
            crate::i18n::Language::ZhCn => $zh,
            crate::i18n::Language::En => $en,
        }
    };
}
macro_rules! wide_msg {
    (Apps)=>{localized!(w!("应用程序"),w!("Applications"))};
    (ChooseApp)=>{localized!(w!("选择应用程序"),w!("Choose an application"))};
    (StarFolder)=>{localized!(w!("收藏文件夹"),w!("Add a favorite folder"))};
    (PickExclude)=>{localized!(w!("选择要排除的目录"),w!("Choose a folder to exclude"))};
    (PickPriority)=>{localized!(w!("选择要调整搜索优先级的项目"),w!("Choose an item for search priority"))};
    (PickIndex)=>{localized!(w!("添加搜索目录"),w!("Add a search folder"))};
    (StarFile)=>{localized!(w!("收藏文件"),w!("Add a favorite file"))};
    (ReadOnly)=>{localized!(w!("无法在程序目录写入配置和索引。请将 EXE 移到可写的本地文件夹后运行。"),w!("Cannot save settings and index. Move Popik to a writable local folder."))};
    (Placeholder)=>{localized!(w!("搜索文件、文件夹和应用"),w!("Search files, folders and apps"))};
    (PrefsTitle)=>{localized!(w!("Popik 设置"),w!("Popik settings"))};
    (GuideTitle)=>{w!("Popik · 使用说明书")};
    (GraphicsError)=>{localized!(w!("无法启动 CPUI。"),w!("Could not start CPUI."))};
    (TrayError)=>{localized!(w!("无法创建托盘图标，程序将退出。"),w!("Could not create the tray icon. Popik will exit."))};
    (RegisterError)=>{localized!(w!("全局快捷键不可用，请从托盘打开设置并更换快捷键。"),w!("Shortcut unavailable. Open settings from the tray to change it."))};
    (HookError)=>{localized!(w!("文件对话框监听启动失败。"),w!("Could not monitor file dialogs."))};
}
// Let Rust validate both sets of format parameters at compile time.
macro_rules! msg_format {
    (ConfirmDelete $(,$arg:expr)* $(,)?)=>{localized!(format!("{}\n\n将请求 Windows 移到回收站。", $($arg),*),format!("{}\n\nWindows will be asked to move it to the Recycle Bin.", $($arg),*))};
    (LastScan $(,$arg:expr)* $(,)?)=>{localized!(format!("上次扫描  {}" $(,$arg)*),format!("Last scan this session  {}" $(,$arg)*))};
    (Items $(,$arg:expr)* $(,)?)=>{localized!(format!("{} 项" $(,$arg)*),format!("{} items" $(,$arg)*))};
    (EmptyStar $(,$arg:expr)* $(,)?)=>{localized!(format!("暂无收藏，选中搜索结果后按 {} 添加" $(,$arg)*),format!("No favorites yet. Select a result and press {} to add it." $(,$arg)*))};
    (StarCount $(,$arg:expr)* $(,)?)=>{localized!(format!("{} 项收藏" $(,$arg)*),format!("{} favorites" $(,$arg)*))};
    (CheckCount $(,$arg:expr)* $(,)?)=>{localized!(format!("校对中 · {} 项" $(,$arg)*),format!("Checking · {}" $(,$arg)*))};
    (IndexCount $(,$arg:expr)* $(,)?)=>{localized!(format!("索引中 · {} 项" $(,$arg)*),format!("Indexing · {}" $(,$arg)*))};
    (Results $(,$arg:expr)* $(,)?)=>{localized!(format!("{} 个结果" $(,$arg)*),format!("{} results" $(,$arg)*))};
    (ParentHint $(,$arg:expr)* $(,)?)=>{localized!(format!("{}    {}  父目录" $(,$arg)*),format!("{}    {}  Parent" $(,$arg)*))};
    (OpenHint $(,$arg:expr)* $(,)?)=>{localized!(format!("Enter  打开     {}  打开所在位置     Esc  收起" $(,$arg)*),format!("Enter  Open     {}  Show in folder     Esc  Hide" $(,$arg)*))};
}
