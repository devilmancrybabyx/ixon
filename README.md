<div align="center">

  <img src="assets/hero-banner.svg" width="900" alt="ixon — Native Rust Windows Icon Customizer" />

  <br /><br />

  <p align="center">
    <a href="https://github.com/devilmancrybabyx/ixon/releases/latest"><img src="https://img.shields.io/github/v/release/devilmancrybabyx/ixon?style=for-the-badge&color=7c5cfc&logo=rust&logoColor=white" alt="Latest Release" /></a>
    <a href="https://github.com/devilmancrybabyx/ixon/releases"><img src="https://img.shields.io/github/downloads/devilmancrybabyx/ixon/total?style=for-the-badge&color=10b981&logo=github" alt="Downloads" /></a>
    <img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078d4?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows 10/11" />
    <img src="https://img.shields.io/badge/Engine-Rust%202024-e05d44?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 2024" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-3b82f6?style=for-the-badge" alt="License MIT" /></a>
  </p>

  <p align="center">
    <a href="#-download--install"><b>Download Installer</b></a> •
    <a href="#-whats-new-in-v20-rust"><b>What's New</b></a> •
    <a href="#-architecture"><b>Architecture</b></a> •
    <a href="#-building-from-source"><b>Build from Source</b></a> •
    <a href="#-legal-disclaimer"><b>Legal</b></a>
  </p>

</div>

---

## Why ixon v2.0 (Rewritten in Rust)

**ixon** replaces the legacy Windows "Change Icon" dialog with a native Rust desktop tool built for instant response, zero runtime bloat, and crisp modern visuals.

- **Native Rust Speed**: Rewritten completely in Rust (`egui` + `glow` OpenGL + `windows` COM + pooled `reqwest`). Installs directly to `C:\Program Files\ixon` for instant cold launches.
- **SteamGridDB Built In**: Replaced the Google Custom Search API with keyless **SteamGridDB** search alongside **Google & Web PNG** and **Icons8**.
- **Instant Next / Previous Pagination**: In-memory page cache + automatic background prefetching of the next page and its thumbnails makes flipping pages virtually instantaneous.
- **Tactile Feedback**: Expanding white 20%-opacity click drop ripple on every button and icon card, plus an animated green checkmark confirmation on apply.
- **Always in the Taskbar & Reliable Settings**: Full Windows taskbar icon (`AppUserModelID`), tray mode for Start with Windows (`--minimized`), and unified in-process view switching so Settings always opens reliably.
- **Automatic Cache Cleanup**: Prunes expired cached thumbnails (TTL + LRU cap) and orphaned `.ico` files automatically on launch.
- **Full Admin Installer (`ixon-setup.exe`)**: Includes a mandatory Legal Disclaimer step, installs to `C:\Program Files\ixon`, registers the Windows Explorer context menu with full Administrator access (`~ RUNASADMIN` + `HasLUAShield`), optional Start with Windows, shortcuts, and an Add/Remove Programs uninstaller.

---

## Visual Previews

<div align="center">
  <img src="assets/demo.gif" width="760" alt="ixon Minecraft Folder Demo" />
  <br /><br />
  <img src="assets/preview.png" width="760" alt="ixon Quick Picker Preview" />
  <br /><br />
  <img src="assets/preview_main.png" width="760" alt="ixon Main Window Preview" />
</div>

---

## Download & Install

Grab the latest release from the [GitHub Releases page](https://github.com/devilmancrybabyx/ixon/releases/latest):

| Asset | Purpose |
| :--- | :--- |
| **`ixon-setup.exe`** | Recommended all-in-one installer. Shows Legal Disclaimer, installs to `C:\Program Files\ixon`, sets up context menu with full Administrator access, optional Start with Windows, and registers uninstaller. |
| **`ixon.exe`** | Standalone portable executable (if you prefer not to run the installer). |

---

## Architecture

<div align="center">
  <img src="assets/architecture.svg" width="900" alt="ixon Rust Architecture Pipeline" />
</div>

```mermaid
flowchart LR
    A["Explorer Context Menu<br/>(--quick %1 / %V)"] --> B["ixon.exe<br/>(egui + glow + taskbar icon)"]
    B --> C{"SearchEngine<br/>(Page Cache + Prefetch)"}
    C --> D["Google & Web PNG"]
    C --> E["Icons8 v5"]
    C --> F["SteamGridDB Public API"]
    D & E & F --> G["Image Engine<br/>(Floodfill + Halo Strip + Lanczos3)"]
    G --> H["Multi-Res .ICO<br/>(16 to 256 px PNG frames)"]
    H --> I["Win32 Shell<br/>(SHGetSetFolderCustomSettings / IShellLinkW)"]
    I --> J["SHChangeNotify + WM_COMMAND<br/>Instant Explorer Refresh"]
    B -.->|"background thread"| K["Auto-Prune Cache<br/>(TTL + LRU + Orphan ICO)"]
```

---

## Workspace Structure

```text
ixon/
├── Cargo.toml                  # Rust 2024 workspace
├── crates/
│   ├── ixon-core/              # Config, history, cache auto-prune, providers, image/ICO engine, Win32 shell & legal text
│   ├── ixon/                   # Native desktop GUI (Quick Picker, Customizer, History, Settings, Tray)
│   └── ixon-setup/             # UAC installer wizard (Legal Disclaimer, C:\Program Files\ixon, Context Menu, Uninstaller)
└── assets/
    ├── app_icon.ico / .png
    ├── hero-banner.svg         # Animated SVG hero
    └── architecture.svg        # Animated SVG pipeline diagram
```

---

## Building from Source

### Prerequisites
- Windows 10 or 11 (64-bit)
- Rust stable toolchain (`x86_64-pc-windows-gnu` with MinGW/WinLibs or `x86_64-pc-windows-msvc`)

### Build & Test
```powershell
# Run core unit tests
cargo test --workspace

# Build main app first (ixon-setup embeds target/release/ixon.exe)
cargo build --release -p ixon

# Build self-contained installer
cargo build --release -p ixon-setup
```

Outputs:
- `target\release\ixon.exe`
- `target\release\ixon-setup.exe`

---

## Legal Disclaimer

Copyright (c) 2026 **devilmancrybabyx**. Licensed under the [MIT License](LICENSE).

- **Third-Party Artwork**: ixon is a local search and desktop-customization utility. It does not host, own, or license icons fetched from web search, Icons8, or SteamGridDB. All trademarks, logos, and game icons belong to their respective owners.
- **No Affiliation**: Not affiliated with or endorsed by Microsoft Corporation, Valve Corporation, SteamGridDB, Icons8, or Google LLC.
- **As-Is Warranty**: Provided "AS IS" without warranty of any kind. Users are solely responsible for compliance with applicable licenses and local laws and for approving Windows Registry / Administrator modifications during installation.

<div align="center">
  <sub>Built in Rust by <a href="https://github.com/devilmancrybabyx">@devilmancrybabyx</a></sub>
</div>
