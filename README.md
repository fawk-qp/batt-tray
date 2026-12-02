<p align="center">
  <img src="./assets/banner.svg" alt="batt-tray — Native Wireless Peripheral Battery Monitor" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/fawk-qp/batt-tray/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/fawk-qp/batt-tray/build.yml?branch=main&style=flat-square&label=Build%20Release%20Binaries&labelColor=090B10&color=34D399" alt="Build Release Binaries" /></a>
  <img src="https://img.shields.io/badge/Rust%20%2B%20C%2B%2B17-Win32%20%2F%20libdbus-090B10?style=flat-square&labelColor=00F0FF&logo=rust&logoColor=090B10" alt="Rust + C++17" />
  <img src="https://img.shields.io/badge/Idle%20RAM-4.23%20MB%20WS-090B10?style=flat-square&labelColor=8B5CF6" alt="4.23 MB Idle WS" />
  <img src="https://img.shields.io/badge/Tests-17%20Rust%20%2B%20C%2B%2B-090B10?style=flat-square&labelColor=FF2A85" alt="17 Rust + C++ Tests" />
  <img src="https://img.shields.io/badge/Provenance-SHA256%20%2B%20Attested-090B10?style=flat-square&labelColor=E2E8F0" alt="SHA256 + Attested" />
  <img src="https://img.shields.io/badge/License-MIT-090B10?style=flat-square&labelColor=34D399" alt="MIT License" />
</p>

> **What it is:** a tiny tray utility that shows battery level for wireless mice, keyboards and headphones.
> **Why:** replaces vendor bloatware — one tray icon per device kind, a few MB of RAM, zero runtime dependencies.
> **Run it:** Windows `scoop install batt-tray/batt-tray` (or `build.bat`); Linux `./linux/build.sh` then `batt-tray-linux-cpp`.

Small tray utility that shows battery level for wireless mice, keyboards and headphones. One tray icon per device kind; right-click for refresh, autostart and exit.

- Windows: `NOTIFYICONDATA` icons drawn with GDI/D2D. Battery comes from PnP `DEVPKEY_Bluetooth_Battery`, BLE GATT (`0x180F` / `0x2A19`), and 2.4 GHz vendor HID protocols (Logitech HID++ 2.0, Razer, CompX17/CompX20). Custom VID/PID mappings can be added via `%LOCALAPPDATA%\BattTray\devices.tsv` (see `packaging/devices.example.tsv`; inspect HID devices with `--dump-hid`).
- Linux: `org.kde.StatusNotifierItem` + `com.canonical.dbusmenu` over raw libdbus, no GTK/Qt. Works on KDE, GNOME AppIndicator, Waybar/Hyprland/Sway, XFCE. Supports UPower, BlueZ, `hidpp_battery_*`, and Apple Continuity BLE (`0x004C`).

Hiding empty slots on Windows can be toggled from the tray menu (keeps one anchor icon when nothing is connected), and low-battery alerts (`<=15%` / `<=5%`) can be muted per session or in the menu. Disconnected devices stay in a small history file (`~/.local/state/batt-tray/history.tsv` on Linux, `%LOCALAPPDATA%\BattTray` on Windows) and can be dropped from the tray menu. It is plaintext, you can just delete it.

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Install (Windows Scoop)

```
scoop bucket add batt-tray https://github.com/fawk-qp/batt-tray
scoop install batt-tray/batt-tray
```

## Build

Windows (MSVC + Rust):

```
build.bat
```

Linux:

```
sudo apt install g++ pkg-config libdbus-1-dev   # cargo for the Rust build
./linux/build.sh [output-dir]
```

Binaries land in `dist/`.

## Linux autostart

```
mkdir -p ~/.local/bin
cp dist/batt-tray-linux-cpp ~/.local/bin/batt-tray   # or batt-tray-linux-rust
cp linux/batt-tray.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now batt-tray
```

Flags: `--hide-offline` marks disconnected devices as passive instead of dropping them, `--no-notify` disables low-battery desktop notifications, `--airpods-ble` opts in to unpaired Apple Continuity BLE battery beacons on Linux, `--demo` runs on synthetic data without touching hardware or D-Bus.

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Windows CLI & scripting

Launching `batt-tray-win-cpp.exe` or `batt-tray-win-rust.exe` with no arguments starts the silent Windows tray application. Passing snapshot or diagnostic flags runs in CLI mode without touching an active tray instance:

- `--json` — print a single UTF-8 JSON snapshot to stdout (`percent` is `null` when offline or unavailable; internal device keys, container IDs, and Bluetooth addresses are omitted).
- `--watch [seconds]` — stream text snapshots continuously (or newline-delimited JSON with `--json`) every `1`–`3600` seconds (default `5`).
- `--device <filter>` — filter output by a case-insensitive substring of the slot (`mouse`, `keyboard`, `headphones`) or sanitized device name (requires `--json` or `--watch`).
- `--dump-hid` — inspect vendor HID interfaces (`VID`/`PID`/usage pages) for custom `%LOCALAPPDATA%\BattTray\devices.tsv` mappings.

Verified Windows output examples:

```powershell
> batt-tray-win-cpp.exe --json
{"devices":[{"slot":"mouse","name":"ATK Mouse 8K Dongle","percent":55,"online":true,"charging":false},{"slot":"keyboard","name":"2.4G Wireless Receiver","percent":100,"online":true,"charging":false},{"slot":"headphones","name":"","percent":null,"online":false,"charging":false}]}

> batt-tray-win-rust.exe --json --device mouse
{"devices":[{"slot":"mouse","name":"ATK Mouse 8K Dongle","percent":55,"online":true,"charging":false}]}
```

## Releases

Pushing a `v*` tag builds all four binaries and publishes them with `SHA256SUMS.txt` plus a build provenance attestation. Check a download with:

```
sha256sum -c SHA256SUMS.txt
gh attestation verify batt-tray-win-rust.exe -R fawk-qp/batt-tray
```

`gh attestation verify` is the part that actually proves where the binary came from.

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Memory footprint

No managed runtime, no GUI toolkit on Linux (raw libdbus + StatusNotifierItem), statically linked MSVC build on Windows (`/MT`, `/O1 /Os`). Expected footprint is single-digit MB — **formal measurements are pending**; reproduce with:

```
# Windows: Task Manager → Details → batt-tray-win-*.exe → Memory
# Linux:   /usr/bin/time -v batt-tray-linux-cpp   # "Maximum resident set size"
```

Measured on Windows 11 (10.0.26300) x64, idle tray, no devices connected:

| Binary | OS | RAM (working set) | Private bytes | Binary size |
| :--- | :--- | :--- | :--- | :--- |
| `batt-tray-win-rust.exe` | Windows 11 x64 | **4.23 MB** | 2.98 MB | 273 KB (280,064 B) |
| `batt-tray-win-cpp.exe` | Windows | _pending_ | _pending_ | _pending_ |
| `batt-tray-linux-cpp` | Linux | _pending Linux test_ | — | _pending_ |
| `batt-tray-linux-rust` | Linux | _pending Linux test_ | — | _pending_ |

Reproduce on Windows: Task Manager → Details → `batt-tray-win-*.exe` → Memory (or `Get-Process batt-tray-win-rust | select WorkingSet64`). On Linux: `/usr/bin/time -v batt-tray-linux-cpp` → "Maximum resident set size".

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Supported devices

Battery sources, verified against the code:

- **Generic:** PnP `DEVPKEY_Bluetooth_Battery` (Windows), BLE GATT `0x180F`/`0x2A19`, UPower, BlueZ, `hidpp_battery_*` sysfs (Linux), Apple Continuity BLE `0x004C` (Linux, `--airpods-ble`).
- **Vendor HID 2.4 GHz:** Logitech HID++ 2.0, Razer (HID++ 91), CompX17, CompX20 — VID/PID tables in `windows/cpp/vendor_hid.cpp` / `windows/rust/src/vendor_hid.rs`.

Known devices compiled into the binary:

| Vendor | Protocol | Devices |
| :--- | :--- | :--- |
| Razer | `razer91` | Viper V2/V3 Pro, DeathAdder V3 Pro, Basilisk V3 Pro, Cobra Pro, Naga V2 Pro, Viper/DeathAdder V3 HyperSpeed, Viper Ultimate, DeathAdder V2 Pro, Basilisk Ultimate, Orochi V2, BlackWidow V3 Pro (keyboard) |
| CompX17 | `compx17` | VGN Dragonfly F1 Pro, VGN F2 Pro Max, VXE R1 Pro Max, VXE R1 SE+, VXE MAD R, ATK F1/A9/X1 Ultimate, Zaopin Z2 Mini, Scyrox V8, Dareu A950 |
| CompX20 | `compx20` | Aula F75 (keyboard) |
| Logitech | `hidpp` | any HID++ 2.0 device (Bolt/unifying receivers) |

Custom VID/PID mappings: `%LOCALAPPDATA%\BattTray\devices.tsv` on Windows — template and format in `packaging/devices.example.tsv`; inspect devices with `--dump-hid`.

## Screenshots

Tray-icon screenshots are not in the repo yet — drop them into `docs/screenshots/` (e.g. `docs/screenshots/tray-windows.png`, `docs/screenshots/tray-linux.png`) and reference them here.
