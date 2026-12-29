# <img src="assets/popik.png" width="40" alt=""> Popik

[简体中文](README.md) · **English** · [Download for Windows x64](https://github.com/htyxyt/popik/releases/latest)

**Find a file from the keyboard, or take an Open dialog straight to the folder you were browsing.**

Popik is a portable Windows tool for local file search and folder navigation. The name comes from **pop** and **pick**. Pop up the search box, type a few characters and pick the file.

Windows x64 · Single EXE · Standard user account · Offline · English and Simplified Chinese · MIT

![Compact search with sample results](assets/screenshots/results.png)

## Get started

Download the Windows x64 ZIP from [Releases](https://github.com/htyxyt/popik/releases/latest), extract it into a writable folder and run `Popik.exe`. No installer, elevation, service or external search engine is required.

1. Press `Alt + F`. Type part of a name, pinyin or initials. Select with the arrow keys and press `Enter` to open or `Ctrl + Enter` to go to the parent folder.
2. Start typing while Popik indexes eligible internal fixed drives. Desktop, Documents, Downloads and Start menu folders get an early pass. Adjust the scope in **Settings → Indexing**. The language selector is in the Settings sidebar.
3. Browse to a folder, then open a standard Windows file dialog in another application. Popik tries to take the dialog there. Leave it open, switch folders in the file manager and return to the dialog to follow the new location.

**Upgrading**　Exit Popik from the tray, back up `settings.json` and replace the EXE while keeping the settings and index. Restore the backup if you return to 0.2.0, as the shortcut format has changed. Your saved global shortcut takes precedence over the new default. To change the global shortcut, open **Settings → Shortcuts** from the tray, click the first row, press the new combination and save. `Alt + F` may override another app’s File menu.

Supported sources include File Explorer, Arke, Total Commander, Directory Opus, Explorer++, xplorer², Files, OneCommander, FreeCommander XE, XYplorer, Double Commander, Q-Dir and Pulse. Each can be disabled independently. Some require changes to the title or address bar. See [file manager setup and limitations (Chinese)](FILE_MANAGERS.md).

Popik follows the active pane where supported. Tests covered four panes in Q-Dir and two panes in Arke, Directory Opus, Double Commander and FreeCommander XE. Custom pickers, virtual folders and windows running at different privilege levels may not work.

## Choose a main window and a companion

**Settings → Appearance** lets you choose the layouts independently. The hotkey always opens the selected main layout. Both layouts adapt to the display's DPI. Screenshots show synthetic files and folders.

### Main search

Compact search starts as a single line and expands when you type. The file list starts with favorites and shows names, paths, modification times and sizes for search results.

![File list with filters](assets/screenshots/list.png)

The window starts centered on the monitor containing the pointer. Popik can remember a separate position for each layout. Compact search hides on focus loss. The file list can hide, stay open behind other windows or stay on top. Use the pin to change it temporarily.

<details>
<summary>Window position and focus settings</summary>

![Position and focus options](assets/screenshots/behavior.png)

</details>

### File dialog companion

Use a bar below the dialog or a panel beside it. Both follow the dialog as it moves. The side panel starts with favorites. The bottom bar stays compact until you type.

![Bottom bar](assets/screenshots/bottom.png)

![Side panel](assets/screenshots/side.png)

In a companion, `Enter` enters a folder or submits the selected file to the host application's Open dialog. **The application may immediately send or upload the file.** Press `Ctrl + Enter` to navigate without submitting. Save As dialogs and unconfirmed dialog types only navigate.

After a folder jump, press `Esc` in the focused Open or Save As dialog to cancel it. If you are typing in the companion, the first `Esc` clears the search and returns focus to the dialog.

## Search syntax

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
| `type:image 实验` | Images with 实验 in the name |
| `dir:lab`, `file:report`, `app:code` | Folders, files or applications |

Use **Settings → Indexing → Min. size** to hide small files in main and companion searches. The default is **Any size**. Saving applies the filter immediately. Small files remain indexed and updated. Folders, apps, shortcuts and the favorites shown for an empty query stay visible.

Explicit `size:` conditions override the default minimum for the current query. Use `>`, `>=`, `<`, `<=`, `≥`, `≤`, an exact size or an inclusive range. Bare numbers count bytes. KB, MB, GB and TB use powers of 1024. Include a unit on each endpoint and separate them with `~`, `～` or `..`. Use `size:0` to find empty files or `size:any` to include all sizes.

Search highlights matches and prioritizes apps for ordinary main-window queries. Local commands can be customized. The result menu supports navigation, favorites, copying paths, cut, copy, paste, rename, delete and properties. Delete shows the full path for confirmation and defaults to No. Windows handles recycling and any further prompts. Favorites separate files from folders and distinguish optional Windows favorites from Popik's own.

## Default shortcuts

| Keys | Action |
| --- | --- |
| `Alt + F` | Toggle main search |
| `Enter` / `Ctrl + Enter` | Open the item / go to its parent |
| `↑` / `↓` | Select a result or menu command |
| `→` / `←` | Open the selected result’s context menu / close it and keep the selection |
| `Page Up` / `Page Down` | Move one page |
| `Home` / `End` | First / last result, or move the caret when there are no results |
| `Ctrl + D` | Toggle favorite |
| `F2` | Rename the selected item |
| `Ctrl + Shift + C` | Copy its path |
| `Ctrl + G` | Choose an open folder or favorite folder in a supported file dialog |
| `Esc` | Cancel rename, hide main search or return to the dialog |

With results visible, use `Ctrl + Home` / `Ctrl + End` to move to the beginning or end of the query. During text composition the input method handles arrow keys.

**Tabs and panes**　Popik reads the active folder again when you return to an Open or Save As dialog. Press `Ctrl + G` to see source names and paths, with duplicates merged. Arke lists all folder tabs and panes. File Explorer, Files and OneCommander can list additional folders if their interfaces expose them. Other readers list the current folder of each supported window.

Open Settings from the sliders icon in the top right of the search window or from the tray menu. Toggle search, locate parent, favorite, rename and copy path are configurable. Only the toggle is global. Popik registers `Ctrl + G` temporarily for supported dialogs. No double-tap gestures are used.

## Search scope and ranking

Open **Settings → Indexing** to adjust three independent options.

| Option | Effect |
| --- | --- |
| Included | Toggle drives and common folders separately. Turning off a drive still allows separately enabled folders and custom roots on that drive. |
| Excluded | Skip a folder and all descendants. Saving a scope change rebuilds the index. |
| Priority | Set files or folders to High, Normal, Low or Hide. Toggle or remove individual rules, or restore defaults. Changes apply on save and hidden items remain indexed. |

Both main and companion search rank by priority before relevance. Explicit column sorting overrides ranking and still respects Hide. Folder rules apply to descendants. The most specific path wins. For instance, give your project folder High priority and its archive Low priority.

Windows, program folders, ProgramData, AppData, Windows.old and ordinary names starting with `.`, `~` or `$` default to Low. Start menu folders stay Normal. Recent is hidden. Only indexed items are affected.

![Result priority settings](assets/screenshots/priorities.png)

## Portable data and indexing

- `settings.json`, `index.bin` and the optional [folders.txt](config/folders.example.txt) live next to the EXE. These can contain private paths. Leave them out when sharing Popik.
- On a normal double-click, the launcher exits after starting one resident process from the same EXE. Hover over the tray icon for `Popik.exe` and its PID, then match the PID in Task Manager’s Details tab.
- Include or exclude folders, choose automatic, manual, interval or daily updates per folder, or rebuild from Settings. Automatic updates use local change notifications where supported. For removable drives, use manual updates and wait for active scans to finish before ejecting.
- Startup restores a valid snapshot. Hiding search releases drawing resources and keeps the index available. Normal checks and saves allow searches. Background updates coalesce while you type. If a selection disappears, Popik asks you to select again.
- Upgrades from 0.3.x keep your settings. The expanded scope invalidates the previous snapshot. Turn off drive roots to retain a folders-only scope. Network paths are unsupported. External or unidentified drives are omitted from automatic whole-drive discovery.
- The walker skips unreadable directories, hidden and system entries, reparse points, recycle bins, system volume information and directories such as `node_modules`, `target`, `.git`, `.venv`, `.cache` and `__pycache__`. Readable folders can also be added directly.
- No application-specific folder is excluded by default. Add your own exclusions in Settings. Upgrades can use a compatible older snapshot while checking for missing items when all roots are watched automatically.
- For moves under automatic monitoring, Popik removes obsolete paths and shows new folders before adding descendants in batches. Change notifications are also processed during background checks. See Indexing in Settings for availability warnings.
- First builds publish batches as they arrive, with up to three eligible drives read in parallel. Large directory trees on mechanical disks can take minutes to finish. Popik saves the complete snapshot after scanning.
- Forced rebuilds are available only in Settings. Type during the rebuild and Popik runs the latest query as soon as scanning finishes, while saving in the background.

![Indexing progress](assets/screenshots/indexing.png)

## Performance sample

Popik 0.4.0, Windows x64 Release, one million synthetic entries with caching enabled. On an isolated desktop we measured 30 runs after two warm-ups, from window message to application readiness, excluding display refresh. P95 is the 95th percentile.

| Operation | Median | P95 |
| --- | ---: | ---: |
| Show main search | 6.99 ms | 8.55 ms |
| `sysj`, 100,000 results | 15.88 ms | 18.16 ms |
| `report 010`, 2,691 results | 10.24 ms | 11.86 ms |

After ten seconds hidden, the test process used 70.59 MiB of private committed memory and an 83.14 MiB working set. The disk snapshot was 37.10 MiB. In a separate engine test, a single-hit query had a P95 of 2.51 ms during incremental updates and 2.50 ms while saving. Hardware, paths, names, sort order and result counts affect timings. These figures do not measure a cold disk scan.

See [window tests](src/ui/gui_tests.rs), [cache and typing tests](src/search/bench.rs) and [concurrent updates](src/search/index/latency.rs).

```powershell
$env:POPIK_BENCH_INDEX = "1m"
$env:POPIK_BENCH_CACHE = "1"
$env:POPIK_BENCH_REFRESH = "1"
cargo test --release --locked --bin popik desktop_latency -- --ignored --nocapture
cargo test --release --locked --bin popik refresh_latency -- --ignored --nocapture
cargo test --release --locked --bin popik snapshot_and_typing -- --ignored --nocapture
```

## Build and architecture

Use stable Rust for Windows x64 MSVC, Visual Studio C++ Build Tools and the Windows SDK. Win32 handles windows and messages. Direct2D and DirectWrite handle drawing and text.

```powershell
cargo test --release --locked
cargo build --release --locked --bin popik
.\target\release\popik.exe
```

Run `scripts/package.ps1` to produce a portable ZIP with the binary and license notices in `dist`.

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

## Scope

Priorities include fast wake-up after idle periods, shorter indexing times, responsive search during updates, Chinese matching, multi-monitor behavior and compatibility with more file managers. Popik stays focused on local search and folder navigation. Translation, OCR, screenshots, calculators, file previews, web search, cloud services and telemetry are outside its scope.

## Acknowledgments and license

Thanks to [Everything](https://www.voidtools.com/), [Listary](https://www.listary.com/), [WinShun](https://github.com/LingCore/WinShun), [Lertaro](https://github.com/Lertaro/Lertaro) and [SpaceKnife](https://github.com/DuskXi/SpaceKnife) for inspiration.

The [MIT license](LICENSE) permits commercial use, modification and redistribution with the required copyright and license notices. See [third-party notices](THIRD_PARTY_NOTICES.txt).
