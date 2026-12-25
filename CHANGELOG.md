# Changelog

All notable changes to the **Fontivo** project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [1.2.5] - 2026-12-25

### Fixed & Improved (Includes PR #3 by `@MohamedElashwah`)
- **Arabic/Unicode Windows 11 `.lnk` Path Resolution (`adobe_listener.rs`, `tests/scanner/adobe_scanner.rs`)**:
  - Added cross-platform `LinkTargetIDList` `0xBEEF0004` (v3/v7/v8/v9) UTF-16LE path decoding (`parse_lnk_idlist_unicode_path`), Win32 `MultiByteToWideChar(CP_ACP)` ANSI decoding (`decode_lnk_ansi_bytes`), and `StringData` (`WORKING_DIR` / `RELATIVE_PATH`) fallbacks so Windows 11 `0x1C` shortcuts with Arabic paths resolve reliably with zero PowerShell / zero child processes.
- **Photoshop 2026 Multi-Tab Retention (`adobe_listener.rs`)**:
  - Stopped evicting inactive open Photoshop tabs during tab switching while Photoshop remains running, so all opened documents stay tracked in Adobe Bridge until the host Adobe app exits.
- **Scoped `/FontSet [ ... ]` Parsing for Illustrator `.ai` / PDF Files (`adobe_scanner.rs`)**:
  - Restricted `/Name (...)` extraction strictly to balanced `/FontSet [ ... ]` blocks so Illustrator/PDF OCG layer names (e.g. `Background`, `Artwork Layers`) are never falsely reported as missing fonts.
- **Strict PostScript Weight/Italic/Width Parity on Port `27715` Bridge (`adobe_listener.rs`)**:
  - Replaced legacy substring matching in `POST /activate` and JSON-RPC `queryMissingFonts` / `activateFont` with `find_matching_library_font()` reusing `routes::adobe::matches_design_font()`, enforcing strict parity without falling back to `family` when `postScriptName` is supplied.
- **RTL Bidi Isolation for Mixed Arabic + `.psd`/`.ai` Filenames (`AdobeBridgeView.tsx`)**:
  - Added `dir="ltr"` and `unicodeBidi: "isolate"` to both live open Adobe document headers and manual inspector filenames so mixed Arabic filenames never render scrambled in Arabic RTL mode.

---

## [1.2.4] - 2026-12-24

### Fixed
- **Self-Updater Version Sync & Infinite Re-Update Loop (`auto_updater.rs`)**:
  - Replaced hardcoded `AutoUpdater::CURRENT_VERSION` (`"1.2.1"`) with compile-time `env!("CARGO_PKG_VERSION")` so installed versions always match `Cargo.toml` and never falsely trigger re-downloading the already-installed release.
  - Automatically clears stale `ready_to_install` state and removes obsolete cached installers inside `%LOCALAPPDATA%\Fontivo\Updates` when the app is already up to date.
- **Windows Pending-Reboot Font Deletion Detection (`registry.rs`)**:
  - Added `normalize_pending_reboot_entry()` to properly strip Windows 10/11 `PendingFileRenameOperations` prefixes such as `*1\??\`, `!\??\`, `\??\`, and `\\?\`, ensuring locked fonts already unregistered and queued for reboot deletion immediately display the amber **"Pending Reboot Delete"** badge and banner instead of appearing as active remaining fonts.
- **Adobe Bridge Live Documents vs Manual Scans Isolation (`routes/adobe.rs`, `adobe_listener.rs`)**:
  - Stopped adding manually inspected design files (`manual::...`) into `st.pending_adobe_docs` so **"Live Open Adobe Documents"** strictly displays only documents genuinely open in running Photoshop, Illustrator, or InDesign windows.
  - Added a 2-second grace-period tab-close tracker in `AdobeListener::start_window_monitor` so closing a PSD tab inside Photoshop removes it automatically from Fontivo even while Photoshop remains running, while keeping manual single-font / batch activation working seamlessly.

---

## [1.2.3] - 2026-12-24

### Added & Improved
- **Cloud Pack #16 (`pack-essential-016` — Essential Designer 800) & Single-ZIP Fast Delivery (`cloudPackages.ts`, `manifest.rs`, `routes/fonts_lifecycle.rs`, `routes/essential_fonts.rs`)**:
  - Added Cloud Pack #16 (`pack-essential-016`, 641 curated open-licensed fonts across 139 families, 44.27 MB compressed) hosted on `Fontivo-Fonts v1.0.4`, expanding the cloud catalog to **16 packs (11,580 fonts / 4,430 families)**.
  - Upgraded the Essential Designer ~800 installer (`execute_essential_designer_install`) to use **local-first recursive discovery** across all managed folders followed by **single-ZIP fast delivery** of `fontivo-essential-016.zip` with live progress, SHA-256 verification, extraction into `Fonts/Packs/pack-essential-016`, and automatic cleanup, falling back to Google Fonts CSS2 only for any still-missing families.
- **Local Private `.ZIP` Font Pack Importer (`routes/zip_import.rs`, `routes/dialogs.rs`, `CloudPacksView.tsx`, `WindowsFontsView.tsx`)**:
  - Added native `.zip` file picker (`POST /api/dialogs/pick-zip`) and hardened importer (`POST /api/fonts/import-zip`) with Zip-Slip & zip-bomb guards, `__MACOSX`/hidden file filtering, magic-byte validation, SHA-256 deduplication, and organized storage under `%LOCALAPPDATA%\Fontivo\Fonts\Imported\`.
  - Supports **Library Only** import or **Import + Install in Windows** (System UAC / User scope) with live `BatchJobProgressCard` telemetry from both Cloud Packs and Windows Fonts Restore & Manage.

---

## [1.2.2] - 2026-12-24

### Fixed & Improved
- **Essential Designer ~800 Full 139/139 Resolution, Local-First Discovery & Modal Flow (`protected.rs`, `registry.rs`, `routes/essential_fonts.rs`, `WindowsFontsView.tsx`, `BatchJobProgressCard.tsx`)**:
  - Fixed all 7 resolution misses observed in v1.2.1: replaced 5 Fontshare-only families (`Satoshi`, `Cabinet Grotesk`, `General Sans`, `Clash Display`, `Zodiak`) with 5 verified Google Fonts equivalents (`Josefin Sans`, `League Spartan`, `Tenor Sans`, `Marcellus`, `Abril Fatface`) while keeping Fontshare names protected in `CREATIVE_NAMES`; added CamelCase glued style tokenization (fixing `QuicksandBookOblique-Regular` / `BebasNeueBold`); fixed `Archivo Black` registry family parsing and longest-alias-first matching; and normalized `Big Shoulders Display` -> `Big Shoulders` (achieving **139/139** 100% Google Fonts resolution).
  - Implemented strict local-first recursive discovery across all managed Fontivo folders (`EssentialDesigner`, `Google`, `Packs`, `Imported`, `Custom`, `Extracted`, `Downloads`) before downloading anything online, plus permanent local caching under `Fonts/Google/<SafeFamily>/` so restoring Windows and re-installing reuses 100% of local files with zero redundant downloads.
  - Added `isEssentialCreative` on `WindowsFontItem`, pre-install family source counts (`installedFamiliesCount`, `localOnlyFamiliesCount`, `googleDownloadFamiliesCount`), and `BatchJobProgress` 3-step live progress + post-install summary & `failedFamilies` warning report.
  - Moved the Essential Designer ~800 configurator cleanly into the **"Restore & Manage Fonts"** modal (4-card management grid) and made the `WindowsFontsView` header & filter pills compact and responsive.
- **Adobe Bridge System Font vs RAM-Active Badge Purity (`routes/adobe.rs`, `AdobeBridgeView.tsx`, `DesignInspectorModal.tsx`)**:
  - Added `inRam: boolean` on `ResolvedAdobeFont` and `inRam: number` on `AdobeFontCounts` (`false` for all `status === "system"` Windows fonts like `Gabriola`; `true` only for genuinely RAM-activated local fonts) and prioritized `status === "system"` first in UI badge rendering.
- **System Health Multi-GPU Deduplication & Responsive Layout (`SystemHealthView.tsx`)**:
  - Eliminated duplicate GPU rendering when 2+ GPUs are detected (3-card top KPI row + dedicated `multi-gpu-strip` rendering each GPU once), replaced truncated Engine/UI RAM labels with `flex-wrap` chips, and replaced `+X MB` with explicit `Shared: X MB` / `ذاكرة مشتركة: X MB`.

---

## [1.2.1] - 2026-12-24

### Added & Improved
- **Real-Time Multi-GPU Telemetry (DXGI + Windows PDH) & Background Sampler (`telemetry.rs`, `types.rs`, `SystemHealthView.tsx`)**:
  - Replaced legacy single-display GPU heuristics and synthetic process CPU formulas with a singleton 1000ms background telemetry sampler (`RwLock<TelemetrySnapshot>`) serving `/api/system/resources` and `/api/system/ram-status` in `< 1ms` with zero UI polling stalls.
  - Enumerates **all hardware GPUs** via Win32 DXGI (`IDXGIFactory1::EnumAdapters1`, `IDXGIAdapter3::QueryVideoMemoryInfo`) combined with live Windows PDH counters (`\GPU Engine(*)\Utilization Percentage`, `\GPU Adapter Memory(*)\Dedicated Usage` & `Shared Usage`), displaying both Integrated (Intel/AMD) and Discrete (NVIDIA/AMD) GPUs side by side with genuine utilization %, dedicated VRAM, and shared VRAM.
  - Reports live **Fontivo Engine (`Fontivo.exe`) + WebView2 (`msedgewebview2.exe` descendant tree)** RAM breakdown (`engineRamMb`, `webviewRamMb`, `processRamMb`) and true per-process CPU% deltas across ticks.
  - Stopped polling `/api/system/health` every 2 seconds (now cached for 30s with `?force=true` bypass and auto-invalidation on clean/uninstall/restore/rebuild).
- **Async Multi-Threaded 5 GB Adobe Bridge & Smart Binary PSD/PSB Seeker (`adobe_scanner.rs`, `adobe_listener.rs`, `routes/adobe.rs`, `security.rs`)**:
  - Raised local design file support from 2 GB to **5 GB** and added end-to-end **`.psb` (Photoshop Large Document Format)** support across inspection, workspaces, native file dialogs, and live Adobe window monitoring.
  - Added a **Smart Binary PSD/PSB Section Seeker** (`extract_psd_psb_fonts_smart`) that seeks directly past Color Mode Data, non-XMP Image Resources, Channel Image Data, and Composite Pixels in `O(1)` (skipping `>99.7%` of huge PSD/PSB files and scanning 100+ MB files in milliseconds with zero disk contention).
  - Upgraded the port `27715` Adobe Bridge & window monitor to a bounded multi-threaded worker pool with a **2.5-second Save Debounce**, zero `AppState` lock holding during disk I/O or scanning, and a pure-Rust MS-SHLLINK (`.lnk`) binary parser eliminating all PowerShell child processes.
- **Essential Designer ~800 Fonts Catalog & One-Click Installer (`protected.rs`, `routes/essential_fonts.rs`, `WindowsFontsView.tsx`)**:
  - Curated **139 lightweight Essential Designer families (~800 fonts)** across 5 selectable categories (`UI/UX & Frontend`, `Graphic Design & Branding`, `Motion Graphics & Video`, `Arabic Design & Typography`, `Monospace & Tech HUD`) to help Windows workstations reach the ideal ~1,000-font balance (`~200 Windows Core + ~800 Essential Design`).
  - Added `GET /api/system/essential-designer` and `POST /api/system/essential-designer/install` with parallel local sourcing + Google Fonts downloading, live batch progress tracking (`downloading` -> `installing`), cancellation, and single-UAC System or zero-UAC User installation.
- **Parallel Cached Storage Breakdown (`routes/system.rs`, `SettingsView.tsx`)**:
  - Parallelized `/api/system/storage` directory scanning with `std::thread::scope` + 30-second cache (`?force=true` refresh + scan latency badge), adding dedicated `Updates` and `Downloads` buckets plus live `appVersion` reporting.

---

## [1.2.0] - 2026-12-24

### Added & Improved
- **Multi-Threaded API Server & Turbo Batch Font Engine (`api_server.rs`, `batch_engine.rs`, `elevation.rs`, `main.rs`)**:
  - Upgraded the embedded HTTP server (`tiny_http`) to a multi-threaded worker pool (`4–12` concurrent threads) so long-running installs, uninstalls, restores, and UAC prompts never block UI navigation, Windows Fonts Manager, or live progress polling.
  - Built a multi-core parallel **Turbo Batch Engine** for one-click permanent installation into **System Windows Fonts (`C:\Windows\Fonts` + `HKLM`)** via on-demand UAC elevation with HashSet pre-scanning, zero-contention thread-local collectors, single-open batch Registry writes, and instant non-blocking `PostMessageW(WM_FONTCHANGE)` broadcasts.
  - Built a multi-core **Turbo Catalog Uninstaller** that removes Cloud Pack fonts cleanly across **both** System (`C:\Windows\Fonts` / `HKLM`) and User (`%LOCALAPPDATA%\Microsoft\Windows\Fonts` / `HKCU`) scopes + `%APPDATA%\Adobe\Fonts`, matching Registry keys by filename, stopping/restarting `FontCache` when elevated, and scheduling locked files for boot-time deletion (`MoveFileExW`).
- **Live Batch Progress Telemetry & Cancellation (`BatchJobProgressCard.tsx`, `/api/batch-jobs/*`)**:
  - Added real-time progress cards with percentage, `processed / total`, succeeded/skipped/reboot/failed counters, speed (`fonts/s`), ETA, current file name, and safe Cancel support (streaming live progress even across Windows UAC boundaries), synchronized automatically with the Operations Center.
- **Unified System + User Font Synchronization & Clean User Fonts (`state.rs`, `backup.rs`, `WindowsFontsView.tsx`)**:
  - Parallelized startup and live `refresh_system_fonts()` scanning across both `C:\Windows\Fonts` (`HKLM`) and `%LOCALAPPDATA%\Microsoft\Windows\Fonts` (`HKCU`), with clear `System · HKLM` / `User · AppData` badges and a dedicated **User Dir (AppData)** filter tab.
  - Added a dedicated **"Clean User Fonts" (`POST /api/system/windows-fonts/clean-user`)** button and restoration profile (`user_fonts_only`) that backs up and cleans per-user AppData/HKCU fonts with zero UAC required.
  - Replaced blocking `SendMessageTimeoutW(HWND_BROADCAST)` calls, redundant `RemoveFontResourceW`/`AddFontResourceW` GDI loops, and $O(N^2)$ registry snapshot matching with fast NTFS-first paths and $O(N)$ HashMap indexing, cutting restore times by >50x.
  - Removed the misleading `/api/fonts?limit=250` fallback in `WindowsFontsView` and increased timeout to 45s with explicit retry handling.

---

## [1.1.9] - 2026-12-23

### Added & Fixed
- **Adobe Creative Cloud Bridge Improvements (PR #2 by @MohamedElashwah)**:
  - **Windows Recent Document Resolution (`adobe_listener.rs`)**: Added `resolve_from_windows_recent()` to resolve open Adobe documents from `%APPDATA%\Microsoft\Windows\Recent\<doc>.lnk` via `WScript.Shell` when files reside in custom work folders or secondary drives, plus a 15-second miss cooldown and `is_file()` cache invalidation.
  - **Font Width Parity (`routes/adobe.rs`)**: Enforced token-boundary width class matching (`Compressed`, `Condensed`/`Narrow`, `Normal`, `Expanded`/`Wide`) in `matches_design_font()` so `MyriadPro-Cond` never falsely satisfies `MyriadPro-Regular`.
  - **Updated Adobe Bridge Docs (`docs/adobe-integration.md`)**: Aligned port `27715` protocol docs with the embedded HTTP/1.1 + JSON-RPC 2.0 server.
- **One-Click Cloud Pack Batch Controls (`CloudPacksView` + `/api/catalog/{activate-all,install-all,uninstall-all}`)**: Added a dedicated batch action bar in the Cloud Font Packs Hub to **Activate All in RAM**, **Install All Permanently** into Windows/System Fonts, or **Uninstall All from System** (with inline confirmation, protected system-font guards, persistent file cleanup across restarts, and coalesced `WM_FONTCHANGE` broadcasts).

---

## [1.1.8] - 2026-11-27

### Added & Improved
- **Rich Workspace Task Details Modal (`WorkspacesView`)**: Replaced the compact inline task add bar with a dedicated React Portal task creation & editing modal supporting task title, category (`Typography`, `Colors & Brand`, `Design Assets`, `Client Review`, `Final Delivery`), priority, status, due date, detailed instructions/notes, and multi-line sub-step checklists rendered cleanly on each task card.
- **Unified `All Fonts` (`كافة الخطوط`) Filter in Sidebar (`Sidebar`)**: Restored a single clean top filter button (`كافة الخطوط` / `All Fonts`) with the live total font count right above `Active in RAM` without duplicating the count in the sidebar header.
- **Clean Iconography Across All Repositories**: Removed every `Sparkles` icon across `Fontivo-App`, `Fontivo-Site`, and `Fontivo-Fonts`, replacing them with domain-specific icons (`Layers`, `Palette`, `Check`, `CheckCircle2`, `ShieldCheck`, `ArrowUpCircle`).

---

## [1.1.7] - 2026-11-27

### Added & Improved
- **External Developer Link Opening (`POST /api/system/open-url` & WebView2 Handler)**: Added `POST /api/system/open-url` with strict `http://`/`https://` validation (blocking `javascript:`, `file://`, `cmd:`, whitespace, control chars, and shell metacharacters) launching the OS default browser safely (`rundll32.exe url.dll,FileProtocolHandler` on Windows, `open` on macOS, `xdg-open` on Linux), added WebView2 `with_new_window_req_handler` in `src/main.rs` so `<a target="_blank">` links open externally, and wired `openExternalUrl.ts` across `LicensesView.tsx` and `AboutDeveloperModal.tsx`.
- **Sidebar Cleanup & HeaderBar Controls Restoration**: Removed `Quick RAM Boost`, `Font Library` (`all`) filter, and `Collections` accordion from `Sidebar.tsx`, and restored the `HeaderBar.tsx` RAM badge (`system-health` navigation), Language Switcher (`عربي / EN`), and Theme Toggle (Dark / Light) while keeping breadcrumb and Operations trigger removed.
- **ColorStudio Image Extractor Swatches & 1:1 Loupe Alignment**: Fixed `ColorStudioView.tsx` image canvas loupe alignment (`relative inline-block` `canvasWrapperRef`), set `img.crossOrigin = "anonymous"`, and rendered 6-swatch `extractedImagePalette` cards in Tab 2 with copy HEX, `.ASE`, `CSS Vars`, `Tailwind`, and `Add to Studio` actions.
- **Workspaces Overhaul**: Set the `WorkspacesView.tsx` sidebar collapsed by default (`useState(true)`) with a clean zero-overflow collapsed rail, removed the Brand Identity / Guidelines and Typography Pairing / Specimen cards, and overhauled Project Font Files (`ملفات خطوط المشروع` / `Project Font Files`) with full-width responsive rows, real RAM activation, inline role assignment, search, filter, and removal.

---

## [1.1.6] - 2026-11-27

### Fixed & Improved
- **Workspaces Tasks, Brand Identity Sheet & Designs/ PSD Workflow**: Cleaned up Workspaces headings, placed the Add Task input on its own full-width row (`w-full`) with resilient optimistic persistence, upgraded the Brand Identity card into a live Identity Sheet with `Guidelines/styleguide.html` auto-generation on request (`GET /api/workspaces/:id/asset?path=Guidelines/styleguide.html`) and inline modal fallback, removed `BRAND_FOLDER_TEMPLATES`, fixed `open_workspace_folder` (`normalize_workspace_root_folder`) so opening `Designs/` never creates nested `Fonts/`/`Designs/`/`Palettes/`/`Guidelines/` subfolders, increased `upload_workspace_design` streaming limit to `512 MB`, and added `POST /api/workspaces/:id/import-design-dialog` for zero-HTTP-overhead local `.PSD`/`.AI` imports.
- **Minimal Titlebar & Sidebar Count Cleanup**: Streamlined `HeaderBar.tsx` to only the Fontivo icon, title, and window controls (`minimize`, `maximize`, `close`), and removed the duplicate total font count badge from the top of `Sidebar.tsx`.
- **Persistent Operations Clear**: Added `POST /api/system/operations/clear` (`DownloadManager::clear_finished_jobs` + `AppState::clear_finished_operations`) and `localStorage`-backed dismissed operation filtering in `operationsBus.ts` / `OperationsCenter.tsx` so cleared completed/failed/cancelled operations never reappear on subsequent polls.
- **Compact Local & Custom Folder Selector & Team Roles**: Replaced the multi-row `local-folder-chips` wall in `App.tsx` with a compact `local-folder-selector` dropdown with inline Activate/Deactivate/Delete actions, fixed RTL/LTR isolation on the `SystemHealthView` timestamp, and updated developer role badges (`Software Engineer` & `Graphic Designer`) in `LicensesView.tsx` and `AboutDeveloperModal.tsx`.

---

## [1.1.5] - 2026-11-27

### Added & Improved
- **Folder Import Preview & Custom Slice Naming (`ImportPreviewModal`)**: Added dry-run folder scanning (`POST /api/fonts/preview-folder`, `POST /api/dialog/pick-folder-preview`) that validates OpenType headers and checks SHA-256 duplicates before copying, letting users inspect new/duplicate/invalid counts, total MB, and sample families, and customize the slice name (`customFolderName`) before copying into `%LOCALAPPDATA%\Fontivo\Fonts\Imported\<name>\`.
- **Imported Folder Slice Rename & ZIP Export**: Added safe direct-child folder renaming (`POST /api/fonts/rename-folder`) updating disk paths, indexed font records, and collections, plus sandboxed ZIP export (`GET /api/fonts/export-folder?folderPath=...`) for user folders under `Fonts/Imported/` and `Fonts/Custom/`.
- **Storage Breakdown & Safe Cache Cleanup**: Added `GET /api/system/storage-breakdown` (exact byte sizes and file counts across `Imported`, `Custom`, `Google`, `Packs`, `Workspaces`, `Backups`, and `Cache`) and 1-click `POST /api/system/cleanup-cache` to safely purge temporary `.zip`/`.part`/`.tmp` files in `Cache/PackArchives`.
- **Workspace Handover ZIP Bundle, Logo Palette Auto-Extractor & Live `@font-face` Specimen**: Added `GET /api/workspaces/:id/export-bundle` (`<workspace-id>-handover.zip` packaging `Fonts/`, `Palettes/palette.ase`, `Guidelines/styleguide.html`, and `Designs/`), pure Canvas 5-color logo palette extraction (`extractPaletteFromImageData`), and live `@font-face` interactive typography specimen previews with adjustable size (`16px–44px`) and editable text.
- **Performance & Canonical Website Migration**: Split heavy secondary views via `React.lazy` + `<Suspense>` for faster initial bundle load, and migrated canonical website & CDN manifest fallback URLs to `https://fontivo-app.github.io` while preserving GitHub repository links on `Ahmedfahmy8308/Fontivo` and `Ahmedfahmy8308/Fontivo-Fonts`.

---

## [1.1.4] - 2026-11-27

### Fixed & Improved
- **Full-Width Studio Architecture for `WorkspacesView`**: Promoted the Project Color Palette (`Palettes/palette.ase`) to a dedicated full-width studio section using `grid-cols-[repeat(auto-fill,minmax(240px,1fr))]` so color swatch cards stay spacious (`>= 240px`) with zero overlap across `1280px`, `1440px`, `1920px`, and ultra-wide monitors; restructured Typography Pairing + Project Fonts (`xl:col-span-5` / `xl:col-span-7`), full-width Design Assets & Brand Folders (`Designs/` with 2-column asset grid and search filter), and balanced Delivery Tasks + Brand Guidelines (`Guidelines/`, `xl:col-span-7` / `xl:col-span-5`) into cohesive studio sections.
- **Complete Project Fonts Visibility & Live Full-Library Font Search**: Fixed `resolvedProjectFonts` to merge disk `Fonts/`, `projectFonts`, `typography` slots (`headingFont`, `bodyFont`, `accentFont`, `codeFont`), and `customFonts` with deduplication, localized role badges, and 1-click RAM activation; replaced the 180-item `<select>` cap with a real-time debounced full-library font search (`GET /api/fonts?search=<query>&limit=60`) plus instant linked-font and design-file search filters.

---

## [1.1.3] - 2026-11-26

### Added & Improved
- **Ergonomic Workspace Brand Builder (`WorkspacesView`)**: Upgraded Create & Edit Workspace modals with RTL-safe grid layout (`pe-9` & `!appearance-none` select styling), brand logo upload/preview, project target `deadline`, dynamic custom font roles (`customFonts` synced into `Fonts/` and activated in RAM via `activate_workspace_ram`), library font picker with `/api/fonts` fallback fetch, and an inline dynamic color palette builder in both Create and Edit modes.
- **Redesigned Brand Palette, Tasks & Asset Studio**: Rebuilt Color Swatch Cards (`grid-cols-1 sm:grid-cols-2 lg:grid-cols-2 2xl:grid-cols-3 gap-3`) so swatch names, `dir="ltr"` hex codes, and WCAG badges never clip behind action buttons; added task `dueDate` countdowns, `priority`, and `category` with `font-sans` Arabic filter pills and `dir="auto"` text alignment; added 7 one-click brand folder templates, `pinnedAssets` bookmarking, Image Lightbox preview, `Guidelines/styleguide.html` viewer button, `POST /api/workspaces/:id/open-file`, and `DELETE /api/workspaces/:id/folders?path=...` (protecting root folders and traversal).
- **Segmented `Local & Custom` Library & Safe Folder Deletion**: Added `source=local_all`, `bucket` (`custom`, `imported`, `cloud`, `google`), and `folderPath` filtering across `/api/fonts`, `/api/families`, `/api/fonts/custom-buckets`, and `/api/stats` (`localAllCount`/`customBuckets`), paired with segmented sub-category filter tabs, clickable grouped folder chips, and sandboxed `POST /api/fonts/delete-folder` cleanup with inline confirmation.
- **Balanced `UpdaterModal` Status & Action Toolbar**: Restructured the App & Fonts status banners into two balanced sections with aligned header pills, `leading-normal` single-line metadata, high-contrast progress/toast styling, and `whitespace-nowrap` single-line `h-10 px-4` action buttons across English and Arabic RTL.

---

## [1.1.2] - 2026-11-26

### Fixed & Improved
- **Zero-Mock Updater & Resilient CDN Mirror**: Removed hardcoded `v1.0.0`/`1.0.2`/`Today` strings across `LicensesView`, `SettingsView`, `UpdaterModal`, `AboutDeveloperModal`, and `HelpModal`; added fallback to `Fontivo-Site/api/manifest.json` when GitHub API rate-limits or drops TLS, stripped raw CLI trailers from release notes, rebuilt `UpdaterModal` via React Portal with formatted changelog items, and cleaned `App.tsx` ready banner.
- **End-to-End Persistent Project Workspaces (`WorkspacesView`)**: Removed mock fallback fonts/PSDs and connected full real CRUD persistence across creating/editing/deleting workspaces (`DELETE /api/workspaces/:id`), adding/editing/deleting swatches (`POST /api/workspaces/save-palette` + `palette.ase`), linking/copying project fonts (`projectFonts` synced to `Fonts/` & activated in RAM), uploading/scanning/deleting design files (`DELETE /api/workspaces/:id/design-file`), task checklists, and inline brand guidelines editing.
- **Responsive & RTL-Safe Workspace & Settings Layout**: Redesigned `WorkspacesView` subfolder cards, color swatch tiles, hero header, action toolbars, and `%LOCALAPPDATA%` `dir="ltr"` path displays for clean zero-overlap visual order across desktop and narrow viewports.

---

## [1.1.1] - 2026-11-26

### Fixed & Improved
- **Windows Fonts Backup Counting, Delete & Pending-Reboot Tracking**: Fixed `manifest.json` `totalFonts` counting so locked fonts queued for Windows reboot deletion (`PendingFileRenameOperations`) are accurately counted alongside immediately removed fonts, added `pendingRebootDelete` badges/notices in `WindowsFontsView`, skipped redundant re-backups for already queued fonts, and added backup deletion (`POST/DELETE /api/system/windows-fonts/backups`).
- **Fully Responsive Backup & Restore Modals**: Rebuilt Windows Restore and Backup History modals via React Portal with sticky header/footer, clean overflow wrapping for long backup IDs, and fluid breakpoints across mobile/tablet/desktop screens.
- **Unified Windows AppData & Installer Directory Layout**: Consolidated Updates (`%LOCALAPPDATA%\Fontivo\Updates`), Downloads (`%LOCALAPPDATA%\Fontivo\Downloads`), Imported Fonts (`%LOCALAPPDATA%\Fontivo\Fonts\Imported`), Roaming preferences anchor (`%APPDATA%\Fontivo`), and `[Dirs]` creation inside `Setup_Fontivo.iss`; fixed Cloud Packs folder button to open `%LOCALAPPDATA%\Fontivo\Fonts\Packs`, implemented `GET /api/system/info`, and removed empty stray `Downloads\Fontivo` creation.
- **Methodical Font & Folder Import Pipeline**: Unified folder picking and API folder import into `ingest_font_folder_into_library` with OpenType header pre-validation, SHA-256 deduplication, clean organization under `Fonts\Imported\<Folder>\<Family>\`, automatic collection creation, and unified import summary notifications.

---

## [1.0.3] - 2026-11-26

### Fixed & Improved
- **Clean Installer Naming (`Fontivo-Setup.exe`) & Live Website Auto-Sync**: Standardized Windows setup installer filename to `Fontivo-Setup.exe` (keeping version in GitHub Release tags), updated `AutoUpdater` to query GitHub Releases latest API (`tag_name` + `assets[]`), and wired live client-side release sync into `Fontivo-Site`.
- **Unified AppData Storage Architecture**: Consolidated split `AppData\Roaming\Fontivo` and `AppData\Local\Fontivo` directories into one clean `%LOCALAPPDATA%\Fontivo\` hierarchy (`Fonts/{Google,Packs,Custom}`, `Workspaces/`, `Backups/`, `WebView2/`) with idempotent migration, automatic cleanup of empty/duplicate folders, and removal of redundant `.zip` archives after extraction.
- **Large Library Performance & Complete Family Deletion**: Switched library index to single-file compact JSON, eliminated full-vector `FontRecord` cloning in `/api/fonts` and `/api/families`, cached recursive disk usage checks, added batched/memoized `@font-face` card loading, and added `POST /api/fonts/delete-family` to cleanly delete entire font families and prune empty family folders.
- **Smart Duplicate Font Detection**: Implemented SHA-256 content hash, normalized path, and identity metadata duplicate detection on single/multi font uploads (`POST /api/fonts/import-file`), folder import (`POST /api/import-folder`), and folder picker (`POST /api/dialog/pick-folder`) with detailed bilingual skip notifications.
- **Project Workspaces Overhaul**: Expanded Workspaces canvas with collapsible sidebar, Project Logo upload/preview, localized Arabic/English project categories, client & campaign metadata, real library font role pickers, unlimited nested subfolders (`Folder inside Folder`), and direct design file uploads (`.psd`, `.ai`, `.indd`, `.pdf`, `.svg`, `.png`, `.jpg`, `.webp`) with automatic font scanning.

---

## [1.0.2] - 2026-11-26

### Fixed
- **Windows 10/11 Inbox & Codepage System Fonts Classification**: Added missing TrustedInstaller inbox fonts (`msgothic.ttc`, `SimsunExtG.ttf`, `LeelaUIb.ttf`, `SansSerifCollection.ttf`, `CascadiaCode.ttf`, `CascadiaMono.ttf`) and regional `.FON` raster system fonts (`COUE1256.FON`, `COUF1256.FON`, `SERE1256.FON`, `SERF1256.FON`, etc.) to `is_protected_system_font` and `CORE_WINDOWS_FONT_FAMILIES` so they are protected under Windows Core Fonts instead of misclassified as external user fonts.
- **Locked External & Duplicate Font Removal (`FontCache` + `MoveFileExW`)**: Stops Windows `FontCache` service and broadcasts `WM_FONTCHANGE` *before* moving non-system fonts during Windows font reset, and safely backs up + schedules `MOVEFILE_DELAY_UNTIL_REBOOT` deletion (removing stale Registry entries cleanly) for any third-party/duplicate fonts still locked in memory (`os error 32`), with accurate feedback counts in `WindowsFontsView`.

---

## [1.0.1] - 2026-11-26

### Fixed
- **Cloud Font Packs Redirect Allowlist (`release-assets.githubusercontent.com`)**: Added GitHub's official release asset CDN hosts (`release-assets.githubusercontent.com`, `github-releases.githubusercontent.com`, `codeload.github.com`, `media.githubusercontent.com`) to `TRUSTED_DOWNLOAD_DOMAINS` in `security.rs` so `DownloadManager` cleanly follows `302 Redirect` responses from `Fontivo-Fonts v1.0.3` releases while preserving strict SSRF protection.
- **Cloud Packs Batch Queue & Real-Time UI Sync**: Fixed `CloudPacksView` (`handleDownloadAll` reading `res.queued` instead of `res.queuedJobs`), normalized lowercase `camelCase` Rust `JobPhase` values across `CloudPacksView` and `OperationsCenter`, and aligned `/api/catalog/packages` responses with `libraryVersion` & `releaseTag`.

### Improved
- **Live Animated Pack Cards & Aggregate Queue Telemetry**: Added a real-time aggregate download bar (`Active / Queued / Completed`, speed, MB downloaded / total, and active pack + `v1.0.3` tag) plus per-card animated progress bars, speed/MB readouts, retry buttons on failure, and `dir="ltr"` isolation on numeric sizes in Arabic RTL mode.

---

## [1.0.0] - 2026-11-23

### Highlights

- **First Official Production Release of Fontivo**: The ultimate high-performance, open-source font management, brand identity, and creative asset suite for Windows, macOS, and Linux.
- **Ultra-Lightweight Native Rust Core**: Idles at **~38.5 MB RAM** (85% lower memory usage than Electron alternatives) with instant 0.35s cold launch.
- **Zero Windows Registry Bloat**: In-memory font virtualization via Win32 `AddFontResourceExW(FR_PRIVATE)` without writing permanent registry keys or locking files on disk.
- **Built-in Permanent Adobe Creative Cloud Bridge**: Real-time raw TCP socket bridge on `127.0.0.1:27715` activating missing document fonts in Adobe Photoshop, Illustrator, and InDesign in under 10ms.
- **Brand Identity Hub & Client Handoff**: Pure Rust binary Adobe Swatch Exchange (`.ASE`) generator, CSS/Tailwind design tokens, and self-contained interactive `Brand-StyleGuide.html`.

---

### Added

#### Native Rust Core Engine (`src/fontivo_*` / `Cargo.toml`)
- **Transient Memory Loader**: Implemented `font_activator.rs` utilizing Win32 `AddFontResourceExW` with `FR_PRIVATE` flags and OS-wide `WM_FONTCHANGE` broadcasting.
- **Adobe CC Socket Server**: Asynchronous loopback listener on `127.0.0.1:27715` communicating with Adobe CEP extensions and ExtendScript automation.
- **Design File Inspector**: Integrated parser extracting text layers and font metadata from `.psd`, `.ai`, `.indd`, and `.pdf` files without buffering heavy raster layers.
- **Binary Adobe Swatch Exchange Generator**: Native Rust `.ASE` generator creating Big-Endian IEEE 754 floating-point RGB palettes compatible with Photoshop, Illustrator, and InDesign.
- **Pre-Indexed Font Database**: Synchronized with `Fontivo-Fonts v1.0.3` indexing **10,939 unique fonts** across **4,430 families** in **15 SHA-256 verified packs**.
- **Asynchronous Downloader & Safe Extractor**: Multi-threaded HTTP Range resumption engine coupled with `SafeZipExtractor` featuring Zip Slip protection, 200:1 compression ratio limits, 4 GB size ceilings, and font binary signature validation.
- **System Health & Registry Optimizer**: Audits and purges orphaned font registry keys in `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts`, creates automatic timestamped `.reg` backups in `%APPDATA%\Fontivo\Backups\`, and executes working set RAM trimming (`EmptyWorkingSet`).

#### Desktop User Interface (`src/ui/`)
- **Virtualized Specimen Artboard**: Ultra-fast React 19 canvas rendering thousands of font cards with zero UI stutter.
- **4 Distinct View Modes**: Family Grouped, Masonry Grid, Compact List, and Editorial Specimen.
- **Bilingual Internationalization (i18n)**: Seamless English and Arabic localization with comprehensive RTL/LTR layout transitions.
- **Color Studio & Screen Eyedropper**: System-wide Win32 crosshair eyedropper (`/api/color/pick-screen`) with circular lens feedback, WCAG 2.1 contrast calculations (AAA/AA ratings), and six mathematical color harmonies.
- **UI/UX Typography Laboratory**: Interactive component testing paired with **Tabular Figures verification** and geometric **Type Scale Generator**.
- **Real-Time 2-Second Telemetry**: Live RAM and CPU streaming monitor with active working set memory optimization.

#### Packaging & Distribution
- **Inno Setup 6 Installer (`Fontivo-v1.0-Setup.exe`)**: Non-elevated least-privilege installation (`PrivilegesRequired=lowest`) into `{autopf}\Fontivo` with complete PE VersionInfo metadata and `SHA256SUMS` verification (`4.30 MB`).
- **macOS & Linux Release Channels**: Precompiled SHA-256 verified release tarballs (`Fontivo-macos-arm64.tar.gz`, `Fontivo-macos-x86_64.tar.gz`, `Fontivo-linux-x86_64.tar.gz`) installed safely via `raw.githubusercontent.com/.../scripts/install.sh` with `--from-source` compilation support.
- **GitHub Artifact Attestations**: Free cryptographic SLSA build provenance (`actions/attest-build-provenance`) generated for every official release asset.

---

### Security Hardening

- **Loopback Binding**: Rebound all HTTP and TCP socket listeners strictly to IPv4 `127.0.0.1` (mitigates CWE-668 / CWE-200).
- **Strict CORS Protection**: Implemented strict Origin header validation, rejecting foreign browser requests with `403 Forbidden` (mitigates CWE-346).
- **Path Traversal Elimination**: Enforced cryptographic canonicalization containment checks across all static and file streaming endpoints (mitigates CWE-22).
- **Request Body Capping**: Implemented hard 10 MB payload limits on all incoming HTTP POST requests to prevent OOM denial-of-service (mitigates CWE-400).
- **Directory Traversal Limiter**: Capped recursive folder scanning depth at 12 levels and 50,000 files maximum (mitigates CWE-674).
- **Least Privilege Execution**: Embedded Windows manifest specifying `requestedExecutionLevel level="asInvoker"`.
- **System Font Isolation**: Ensured Windows system fonts are excluded from bulk RAM activation, preventing registry and GDI table pollution.

---

## [Unreleased]

### Planned Features
- Variable font continuous axis sliders (Weight, Width, Slant, Optical Size).
- Web font subsetter with WOFF2 compilation and glyph optimization.
- Figma Desktop local font helper integration.
- macOS CoreText and Linux Fontconfig memory font virtualization backends.
