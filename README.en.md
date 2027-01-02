<p align="center">
  <img src="assets/popik.png" width="80" alt="">
</p>

<h1 align="center">Popik</h1>

<p align="center">
  <strong>Lightweight local file search and folder navigation for Windows</strong><br>
  Press <kbd>Alt</kbd> + <kbd>F</kbd> to find a file. Return to Open or Save As to pick up where you left off in your file manager.
</p>

<p align="center">
  <a href="https://github.com/htyxyt/popik/releases/latest"><strong>Download for Windows x64</strong></a> ·
  <a href="MANUAL.md">User guide (Chinese)</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#window-layouts">Window layouts</a> ·
  <a href="#search-syntax">Search syntax</a> ·
  <a href="#performance">Performance</a> ·
  <a href="README.md">简体中文</a>
</p>

<p align="center">
  <img src="assets/screenshots/results.png" width="680" alt="Searching for 实验 returns a folder, documents, a script and a spreadsheet">
</p>

**Popik** takes its name from **pop** and **pick**. Pop up the search box, type a few letters and pick a file. When you need the same file as an attachment, you can search right in the file dialog.

Built with Rust, [CPUI](https://github.com/DEEIX-AI/cpui) and Win32, Popik runs from a **single EXE** on a standard Windows account. No installer, elevation, system service or separate search engine is required. Search and indexing work offline. The interface supports English and Simplified Chinese. [MITNC-1.0 license](LICENSE).

Popik supports [13 file managers](FILE_MANAGERS.md). In a [0.7.9 test with one million synthetic records](#performance), main search opened in **2.58 ms** at the median.

**New in 0.8.2**　New queries respond faster while Popik is sorting large result sets by path. Use `Tab` and `Shift + Tab` to switch categories or `Ctrl + T` to pin the main window temporarily. [Read the release notes](https://github.com/htyxyt/popik/releases/tag/v0.8.2)

## Quick start

Choose either download for Windows x64. Both contain the same executable.

| Download | How to use it |
| --- | --- |
| [Popik.exe](https://github.com/htyxyt/popik/releases/latest/download/Popik.exe) | Save it in a writable folder and double-click to run |
| [Full ZIP](https://github.com/htyxyt/popik/releases/download/v0.8.2/Popik-v0.8.2-win-x64.zip) | Extract and run `Popik.exe`. The archive also includes `LICENSE` and `THIRD_PARTY_NOTICES.txt` |

Both license texts are embedded in the EXE. To read them offline, select **Settings → About → View licenses**. You can also run `.\Popik.exe --licenses` in PowerShell from the program folder to read them without starting the indexer. Change the interface language in the Settings sidebar.

| To do this | Try this |
| --- | --- |
| Open a spreadsheet | Press `Alt + F`, type part of the name, select a result with ↑ ↓ and press `Enter`. For Chinese names such as 实验数据, try `sysj` or `shiyanshuju` |
| Go to the containing folder | Press `Ctrl + Enter` on a result. To copy its path, press `Ctrl + Shift + C` |
| Save a document in the folder you were browsing | Open the folder in your file manager, switch back to your editor and choose Save As. Popik tries to take the Windows dialog there |
| Choose among open folders | Open the folder menu (default `Ctrl + G`) in a standard file dialog to choose an open folder or a favorite |

On first launch Popik gives Desktop, Downloads, Documents and Start menu folders an early pass, then fills in eligible internal fixed drives in batches. **You can search while indexing continues.** A full scan may take several minutes on a mechanical disk with many folders.

By default, Popik releases the main search shortcut while a fullscreen app or game is in front. You can turn this off in **Settings → Window options**.

Enable **Start with Windows** on the same page to run in the tray at sign-in. This creates `Popik.lnk` in your Startup folder without writing a registry startup entry. The option is off by default. Turn it off and save before moving or removing the program.

If `Alt + F` conflicts with an app's File menu, open **Settings → Shortcuts** from the tray, click the first row, press a new combination and save. Upgrades preserve your shortcut.

## Window layouts

Open **Settings → Layout** from the sliders icon in search or from the tray. Choose a layout in each row, then click **Save**. The two choices are independent.

Settings has four sections, **Appearance**, **Index & search**, **Auto jump** and **Actions**. **About** appears separately at the bottom of the sidebar.

Click **Find settings** in the sidebar or press `Ctrl + F` to search names, descriptions and current shortcuts across all pages. Try “Always on top” or “Excluded”. Use the arrow keys and `Enter` to jump to it. `Esc` leaves the finder. Blue dots mark pages with changes. **Save** and **Cancel** apply to all pages.

Right-click the tray icon and choose **File index** to check indexing progress or **About** to go directly to the About page. [Settings → About](assets/screenshots/about-en.png) shows the version, the story behind the name, the project URL and a separate **Read offline** button for the built-in Chinese user guide. Press Tab to switch between chapters and text, or Esc to close. Run `Popik.exe --guide` to read it without starting the index. Click the URL to open the project in your default browser, or use **Copy URL** or `Ctrl + C` to copy the address. Popik does not check for updates.

- **Main search** opens with `Alt + F`. Pick **Search bar** for a single line that expands as you type, or **File list** to compare paths, dates and sizes.
- **Companion** follows standard file dialogs. Choose **Bottom bar** or **Side panel**, or turn off the companion without changing main search.

![Layout settings with File list selected for main search and Bottom bar for the companion](assets/screenshots/settings-en.png)

## Picking files in a dialog

Say you are attaching a file to an email. Your file manager already has the project folder open. Click Attach and Popik tries to take the standard Open dialog to that folder. Leave the dialog open. Enter a subfolder, go up a level, switch tabs or use a different file manager. When you return, Popik checks the active folder in the last file manager window you used.

You can also type directly below the dialog. Here, pinyin initials, a file extension and a size limit narrow the results to a single text file.

![Bottom bar with initials, extension and size filters](assets/screenshots/bottom.png)

> [!IMPORTANT]
> Pressing `Enter` on a file in the companion submits it to the application's Open dialog. **The app may immediately send or upload the file.** Press `Ctrl + Enter` to go to the folder without submitting. In Save As and unconfirmed dialogs, Popik only navigates.

When you switch quickly between file managers, Popik follows only the last window you used. It skips automatic navigation if the lookup times out, the active path is ambiguous or you are editing the dialog's address bar. If you change folders while a lookup is pending, Popik discards the delayed result.

Change the default `Ctrl + G` in **Settings → Actions → Shortcuts → Show folder menu**. Once saved, the new shortcut works in both the file dialog and its companion search box.

The folder menu shows source names and paths, merging duplicate folders. Available folders and favorites appear first. Slower tabs are appended at the end. Click a folder or use the Up and Down arrow keys and press `Enter`. If a manager exposes only short tab names, visit the tab and wait for the address bar to update. Some custom tabs cannot be identified. See [file manager support](FILE_MANAGERS.md#支持范围). With the companion visible, the menu opens beside its search bar and adjusts to the available space. With the companion off, the same border-only menu opens near the dialog. Choosing a folder never submits a file. You can pause automatic navigation from the tray.

To keep an app’s default folder, open **Settings → Excluded apps**. Drag the crosshair onto its window or click **Choose EXE**. Check the executable path and click **Save**. A matching full path disables automatic navigation for that app. Companion search and the folder menu stay available. Remove the entry and save to restore automatic navigation. [View Excluded apps](assets/screenshots/jump-exceptions-en.png).

<details>
<summary>13 supported file managers and tab support</summary>

Supported sources include File Explorer, Arke, Total Commander, Directory Opus, Explorer++, xplorer², Files, OneCommander, FreeCommander XE, XYplorer, Double Commander, Q-Dir and Pulse. Each can be disabled independently in **Settings → File managers**.

- Popik can follow window switches. Following a tab switch in the same window was also verified in all 12 third-party managers. Native Windows 11 tabs remain unverified.
- The folder menu can list background folders directly in Arke, Directory Opus (standard installation at normal privileges) and Pulse. File Explorer lists the folder views Windows exposes.
- Visit tabs first in Files, Explorer++, Q-Dir, Total Commander and Double Commander. OneCommander, FreeCommander XE, XYplorer and xplorer² usually expose only the current folder of each window.
- Enable **Show current directory in the main window title bar** in Double Commander. In FreeCommander XE, set **Main window title** to `[path]`.
- Some managers require a visible address bar or a specific title format. Custom pickers, virtual folders and windows at different privilege levels may not work. See [file manager setup and limitations (Chinese)](FILE_MANAGERS.md).

</details>

## Search syntax

The offline Chinese guide under **About** includes a [keyword reference](MANUAL.md#搜索关键词速查), [file types](MANUAL.md#文件类型与分类) and [size and combination filters](MANUAL.md#大小与组合条件). Select an example and press `Ctrl + C` to copy it.

Start typing to show **All, Folders, Apps, Office docs, Text, Code, Images, Audio, Video, and Archives** below the search box. Your selection applies alongside any filters you type. Choose **All** to remove only the category filter. Clearing the input also resets the category. To hide the bar in both main and companion searches, turn off **Settings → Window options → Show categories**.

Apps includes EXE files and Windows shortcuts to EXEs. Matching commands also appear in main search. Office docs covers Word files, PDFs, spreadsheets (including CSV) and presentations. Text includes TXT, Markdown, RTF and logs. Code includes source files, scripts and common configuration files. Each file belongs to at most one specific category. Other file categories use the original filename and its actual extension.

Search includes the full filename and extension. Spaces mean AND. Filter keywords are English only and case-insensitive. Letters, digits, punctuation and operators can be full-width or half-width.

| Query | Matches |
| --- | --- |
| `report png` | Both strings anywhere in the name, including `report.png.bak` |
| `report *.png` or `report ext:png` | Names containing report with an actual PNG extension |
| `sysj` or `shiyanshuju` | Initials or full pinyin for 实验数据 |
| `"lab notes"` | A phrase including spaces |
| `sensor (hot OR cold) NOT draft` | Grouped alternatives and exclusions |
| `path:papers report` | Parent path contains papers and filename matches report |
| `report size:>10MB` | Files larger than 10 MiB with report in the name |
| `size:1MB..5MB` or `size:1MB~5MB` | Between 1 and 5 MiB, inclusive |
| `size:<=10KB ext:txt` | TXT files up to 10 KiB |
| `类型：图片` | The literal text 类型：图片 in a filename |
| `type:doc report` | Office documents with report in the name |
| `type:text notes`, `type:code main` | Text files matching notes or code files matching main |
| `type:image 实验` | Images with 实验 in the name |
| `dir:lab`, `file:report`, `app:code` | Folders, files or applications |

Use **Settings → Search results → Filters → Minimum file size** to hide small files in main and companion searches. In v0.8.2 the size setting is directly under Search results. The new tabs and custom filters are available in the subsequent preview. New profiles default to **3 KiB**. Existing settings are preserved. The filter applies to files and shortcuts using their own size. Folders, EXE files and favorites shown for an empty query stay visible. Select **Any size** to remove the limit. Small files remain indexed.

Explicit `size:` conditions override the default minimum for the current query. Use `>`, `>=`, `<`, `<=`, `≥`, `≤`, an exact size or an inclusive range. Bare numbers count bytes. KB, MB, GB and TB use powers of 1024. Include a unit on each endpoint and separate them with `~`, `～` or `..`. Use `size:0` to find empty files or `size:any` to include all sizes.

Popik highlights matches, prioritizes apps for ordinary main-window queries and supports custom local commands.

## Working with results

When you invoke main search from an enabled file manager, matches in its active folder and subfolders come first within each priority level. Companion search uses the current file dialog folder. Matches elsewhere remain available. If the folder cannot be identified, global ranking applies. Clicking a column header overrides this order.

To compare files with the same name, select **File list** in **Settings → Layout**. Check the folder, modification time and size, click a column to sort, or pin the list to keep it on top.

![A file list with folders, dates and sizes](assets/screenshots/list.png)

If the selected file disappears during a background refresh, select a result again before opening it. Mouse clicks and result menu actions also check their original target.

### Launch apps with commands

New configurations include `pwsh` and `cmd`, plus commands for available Windows tools. Use `jsq` for Calculator, `bj` for Notepad, `rw` for Task Manager and `jt` for Snipping Tool. Type the full name in main search and press `Enter` to launch the app.

Open **Settings → Actions → Commands** to rename, remove or add commands. After editing, click **Confirm**, then **Save**. Popik keeps your saved list as is, including any deletions.

- **From a result** — Right-click an app in main search and choose **Add command**. Right-click an existing command to edit it.
- **From a running app** — Click **Add command**, then drag the crosshair onto the app window. Review the name and path. You can also click **Browse** to select a local EXE.
- **From a shortcut** — Choose a shortcut to a local EXE without arguments. Popik saves the executable path. If the app moves or is removed, launching the command opens the editor so you can choose a new target.

Adding text after the name continues ordinary file search. Companion search skips commands.

![Commands with built-in Windows tools](assets/screenshots/commands-en.png)

### Customize the context menu

Right-click a result to open its menu at the pointer. Press `→` at the end of the query to open the menu below the selected item, or above it if space is limited. Use the menu to manage favorites, copy paths, cut, copy, paste, rename, delete or view properties. Delete shows the full path for confirmation and defaults to Cancel. Windows handles recycling and any further prompts.

In **Settings → Context menu**, drag commands between sections or reorder them within a section, then select **Save**. The top row holds four commands. Adding a fifth moves the previous last command to the main list. Open stays first in the list. You can also select a command with the arrow keys, use `Ctrl + ↑ / ↓` to reorder it and press Space to change sections.

**More options** automatically lists Windows commands you can drag to the left. Popik checks the menus for a text file, a folder and its own EXE. To add commands for another file type or folder, choose **From file…** or **From folder…**. Popik reads the menu without running commands or saving the selected path in settings.

The main menu and its submenus have a thin border and no shadow. Available commands depend on the selected result. Commands moved to the outer menu disappear from More options. Only enabled top-level commands with a unique identifier can be moved. Submenus and other extensions remain available in More options.

<details>
<summary>Result menu</summary>

![Result menu with keyboard shortcuts](assets/screenshots/result-menu.png)

![Drag commands between the top row, main list and More options](assets/screenshots/menu-settings.png)

</details>

<details>
<summary>Window position, focus and favorites</summary>

- The search bar hides on focus loss unless pinned. The file list can hide, stay open behind other windows or stay on top. Main search starts centered on the monitor containing the pointer. Popik can remember each layout's last position.
- The side panel shows favorites when the query is empty. Files and folders are grouped separately, with optional Windows favorites. Both companion layouts move with the file dialog.
- Windows scale to the display's DPI. Screenshots use sample files and folders. Companion screenshots show just the Popik portion.

![Window position, file list behavior and category visibility](assets/screenshots/behavior-en.png)

![Side panel showing favorite folders and files](assets/screenshots/side.png)

</details>

## Default shortcuts

| Keys | Action |
| --- | --- |
| `Alt + F` | Toggle main search |
| `Enter` / `Ctrl + Enter` | Open the item / go to its parent |
| `↑` / `↓` | Select a result or menu command |
| `→` / `←` | Move the caret. At the end with no text selected, `→` opens the result menu. Use the arrow keys to move between pinned commands. Press `Esc` to close one menu level at a time and keep the selection. |
| `Page Up` / `Page Down` | Move one page |
| `Home` / `End` | First / last result, or move the caret when there are no results |
| `Ctrl + D` | Toggle favorite |
| `F2` | Rename the selected item |
| `Ctrl + Shift + C` | Copy its path |
| `Ctrl + ,` | Open Settings from search |
| `Ctrl + O` / `Menu` | Open the selected result’s menu. |
| `Tab` / `Shift + Tab` | Cycle forward or backward when the category bar is visible. |
| `Ctrl + T` | Toggle the main window’s pin. It turns blue when pinned and resets when you hide the window. |
| `Alt + Enter` | Show file or folder properties |
| `Ctrl + G` | Choose an open folder or favorite folder in a supported file dialog |
| `Esc` | Close the result menu or cancel renaming first. Press again to hide main search or cancel the file dialog from companion search. |

With results visible, use `Ctrl + Home` / `Ctrl + End` to move to the beginning or end of the query. During text composition the input method handles arrow keys.

In **Settings → Actions → Shortcuts**, you can change the keys for toggling search, locating the parent folder, favorites, renaming, copying paths, the folder menu, Settings, properties, the result menu and pinning. Click a binding, press the new keys and select **Save**. Press `Esc` to cancel recording. Fixed shortcuts appear below. Only the search toggle is global. Popik temporarily registers the folder menu shortcut in supported file dialogs. This guide shows the defaults.

Press `Esc` in the companion search box or the Open or Save As dialog to cancel the dialog. The companion waits for you to release the key. If you switch windows while holding it, the dialog stays open. If the folder menu is open, press `Esc` once to close the menu and again to cancel the dialog.

<details>
<summary>Shortcut settings</summary>

![Configurable shortcuts](assets/screenshots/shortcuts.png)

</details>

## Performance

Popik **0.7.9** was measured on Windows x64 with [one million synthetic records](src/search/index.rs) and index caching enabled. Each of three Release test processes ran 2 warm-up iterations and 30 measured iterations on an isolated desktop. The table reports the medians of the three per-process medians and P95 values. P95 is the 95th percentile.

| Operation | Results | Median | P95 |
| --- | ---: | ---: | ---: |
| Show main search | — | 2.58 ms | 4.18 ms |
| Type `sysj` | 100,000 | 32.17 ms | 37.20 ms |
| Type `report 010` | 2,691 | 6.86 ms | 8.12 ms |
| Scroll search results (one wheel event) | 2,691 | 0.87 ms | 4.25 ms |

Timings run from the window message until Popik finishes painting. Each process also measured 120 wheel events, 60 in each direction, including the GDI flush. Display refresh is outside the measurement.

After hiding the window for 1 second and then idling for 10 seconds, the median private working set was **54.05 MiB**, private committed memory was 55.67 MiB, and total working set was 68.23 MiB. Directory counts, path lengths and background updates can affect memory and latency.

<details>
<summary>Earlier measurement with a real index (0.4.4)</summary>

On one Windows x64 PC, Popik **0.4.4** was ready to search about **0.70 seconds** after starting with an existing index of **1,908,870 local entries**. Ten seconds after hiding the search window, the test process had a **132.26 MiB private working set**, 140.25 MiB of private committed memory and a 148.82 MiB total working set.

| Operation | Results | Median | P95 |
| --- | ---: | ---: | ---: |
| Show main search | — | 7.86 ms | 12.37 ms |
| Type `pdf` | 25,937 | 16.96 ms | 29.16 ms |
| Type `doc` | 10,150 | 11.31 ms | 13.99 ms |

The Release build used a frozen copy of a real index on an isolated desktop, with live checks disabled. Timings cover 30 runs after two warm-ups, from the window message to application readiness, excluding display refresh. P95 is the 95th percentile. The startup figure measures restoring an existing index. A first disk scan takes longer.

After results appeared, the private working set measured 130.49 MiB for `pdf` and 143.49 MiB for `e` with 1,324,087 matches. These are point samples. Directory counts, path lengths, result counts, background checks and disk activity affect memory and latency. Startup usage can be higher.

</details>

<details>
<summary>Reproduce the synthetic benchmark</summary>

See [window tests](src/ui/gui_tests.rs), [cache and typing tests](src/search/bench.rs) and [concurrent updates](src/search/index/latency.rs).

```powershell
$env:POPIK_BENCH_INDEX = "1m"
$env:POPIK_BENCH_CACHE = "1"
$env:POPIK_BENCH_IDLE_SECS = "10"
foreach ($run in 1..3) {
    cargo test --release --locked --bin popik desktop_latency -- --ignored --nocapture --test-threads=1
    if ($LASTEXITCODE) { throw "Benchmark run $run failed" }
}
cargo test --release --locked --bin popik refresh_latency -- --ignored --nocapture
cargo test --release --locked --bin popik snapshot_and_typing -- --ignored --nocapture
```

</details>

## Search scope and ranking

Choose folders to include or exclude in **Settings → File index**. Adjust filters and path priorities in **Settings → Search results**.

| Option | Effect |
| --- | --- |
| Included | Toggle drives and common folders separately. Turning off a drive still allows separately enabled folders and custom roots on that drive. |
| Excluded | Skip a folder and all descendants. Saving a scope change rebuilds the index. |
| Filters | Hide files by size, final extension, literal text or a regular expression. Patterns only match filenames. Use `(?i)` to ignore case. Add several extensions at once with `tmp, .bak, *.log`. Office lock files and incomplete downloads have separate switches. Turn off Enable filters and save to pause this page’s rules. |
| Priority | Set files or folders to High, Normal, Low or Hide. Drag a rule to a group or press Esc to cancel the drag. Use ↑ ↓ to select, ← → to change priority and Delete to remove a rule. Reset rules restores defaults. Changes apply on save and hidden items remain indexed. |

In **Included**, choose an update mode for each folder. For **Interval**, enter a whole number and choose minutes, hours or days. Intervals range from 1 minute to 7 days. For **Daily**, enter a 24-hour time or use the plus and minus buttons to adjust it in 15-minute steps. Saving schedule changes alone does not rebuild the index.

Click the refresh button in a row to update just that folder. Hover over it to check the last scan time for this session or see why the button is unavailable. Save changes to the folder list before refreshing.

Both main and companion search rank by priority before relevance. Explicit column sorting overrides ranking and still respects Hide. Folder rules apply to descendants. The most specific path wins. For instance, give your project folder High priority and its archive Low priority.

Windows, program folders, ProgramData, AppData, Windows.old and ordinary names starting with `.`, `~` or `$` default to Low. Start menu folders stay Normal. Recent is hidden. Only indexed items are affected.

<details>
<summary>Priority settings, index updates and skipped folders</summary>

![Per-folder update schedules](assets/screenshots/index-en.png)

![Path priorities](assets/screenshots/priorities-en.png)

![Filters for size, extensions, keywords and regular expressions](assets/screenshots/filters-en.png)

- Automatic updates use local change notifications where supported. For removable drives, use manual updates and wait for active scans to finish before ejecting.
- Startup restores a valid snapshot. Hiding search releases drawing resources and keeps the index available. Normal checks and saves allow searches. Background updates coalesce while you type. If a selection disappears, Popik asks you to select again.
- Turn off drive roots to retain a folders-only scope. Network paths are unsupported. External or unidentified drives are omitted from automatic whole-drive discovery.
- The walker skips unreadable directories, hidden and system entries, reparse points, recycle bins, system volume information and directories such as `node_modules`, `target`, `.git`, `.venv`, `.cache` and `__pycache__`. Readable folders can also be added directly.
- No application-specific folder is excluded by default. Add your own exclusions in Settings. Upgrades can use a compatible older snapshot while checking for missing items when all roots are watched automatically.
- For moves under automatic monitoring, Popik removes obsolete paths and shows new folders before adding descendants in batches. Change notifications are also processed during background checks. See Indexing in Settings for availability warnings.
- First builds publish batches as they arrive, with up to three eligible drives read in parallel. Large directory trees on mechanical disks can take minutes to finish. Popik saves the complete snapshot after scanning.
- Forced rebuilds are available only in Settings. Type during the rebuild and Popik runs the latest query as soon as scanning finishes, while saving in the background.

![Indexing progress](assets/screenshots/indexing.png)

</details>

## Upgrades and portable data

Exit Popik from the tray, back up `settings.json`, and replace `Popik.exe` while keeping your settings and index. Restore the old settings backup if you return to 0.2.0. Upgrading from 0.3.x may rebuild the index because the scope has expanded.

| File next to the EXE | Purpose |
| --- | --- |
| `settings.json` | Settings, favorites, shortcuts and local commands |
| `index.bin` | Local index reused on the next launch |
| [`folders.txt`](config/folders.example.txt) | Optional additional folders |

These files may contain private paths. When sharing Popik, use the original EXE or ZIP from [Releases](https://github.com/htyxyt/popik/releases/latest).

Hiding the window releases drawing resources while keeping the index in memory. Hover over the tray icon to see Popik and the current hotkey.

## Build and architecture

Use stable Rust for Windows x64 MSVC, Visual Studio C++ Build Tools and the Windows SDK. [CPUI](https://github.com/DEEIX-AI/cpui) renders [main and companion search](src/ui/render/search_view.rs), [settings](src/ui/render/options.rs), [result menus, submenus and the folder picker menu](src/ui/popup.rs) and [confirmation dialogs](src/ui/prompt.rs) on the CPU. The interface uses CPUI layouts, virtual lists, buttons, switches, radio buttons, drop-downs, number and time inputs, [drag and drop](src/ui/render/menu_editor.rs) and Windows system fonts. Win32 handles windows and focus, native text inputs, IME, [Windows Shell extensions](src/ui/shell_menu.rs), the system tray and global shortcuts. Popik allocates drawing buffers on first paint and releases them when the window hides.

```powershell
cargo test --release --locked
cargo rustc --release --locked --bin popik -- -C target-feature=+crt-static
.\target\release\popik.exe
```

For distribution, run `.\scripts\package.ps1`. The script remaps local build paths and creates a portable folder and ZIP in `dist`. Use `-OutputDirectory` to select another output location.

For a local preview, run `.\scripts\package.ps1 -PreviewTask DEMO-01` in a Git working tree. Replace `DEMO-01` with your task ID. The script keeps a separate counter for each task in `dist/.preview/` in that working tree. The ZIP name and Settings → About include the task ID, build number and short commit hash. The `-dirty` suffix indicates uncommitted changes. Previews keep the current three-part version.

<details>
<summary>Source layout</summary>

| Location | Responsibilities |
| --- | --- |
| [src/ui](src/ui) | Search windows, companions, settings, rendering and result actions |
| [src/search](src/search) | Scanning, notifications, scheduling, snapshot I/O, query parsing and ranking |
| [src/providers](src/providers) | Built-in adapters for file manager windows and active panes |
| [src/jump](src/jump) | Foreground changes, dialog checks and navigation |
| [Settings](src/settings.rs) and [localization](src/i18n.rs) | Portable preferences and UI strings |
| [Favorites](src/favorites.rs), [launcher](src/launcher.rs) and [keys](src/keys.rs) | Saved items, app commands and shortcuts |
| [assets](assets), [build.rs](build.rs) and [scripts](scripts) | Resources and packaging |

The UI submits queries to a background worker. The scanner maintains the index separately. New queries supersede stale work, including between partitions of large column sorts. File manager adapters report the active folder and leave dialog navigation to the jump module.

</details>

## Scope

Priorities include fast wake-up after idle periods, shorter indexing times, responsive search during updates, Chinese matching, multi-monitor behavior and compatibility with more file managers. Popik stays focused on local search and folder navigation. Translation, OCR, screenshots, calculators, file previews, web search, cloud services and telemetry are outside its scope.

## Acknowledgments and license

Thanks to [Everything](https://www.voidtools.com/), [Listary](https://www.listary.com/), [WinShun](https://github.com/LingCore/WinShun), [Lertaro](https://github.com/Lertaro/Lertaro) and [SpaceKnife](https://github.com/DuskXi/SpaceKnife) for inspiration.

The [MITNC-1.0 license](LICENSE) permits commercial use, modification and redistribution by eligible users, but grants no rights to Anthropic and other excluded parties defined in the license. See the license for its terms and the [third-party notices](THIRD_PARTY_NOTICES.txt) for dependency licenses and attribution.
