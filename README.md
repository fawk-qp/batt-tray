<p align="center">
  <img src="./assets/banner.svg" alt="batt-tray — Native Wireless Peripheral Battery Monitor" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/fawk-qp/batt-tray/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/fawk-qp/batt-tray/build.yml?branch=main&style=flat-square&label=Build%20Release%20Binaries&labelColor=0D1117&color=161B22" alt="Build Release Binaries" /></a>
  <img src="https://img.shields.io/badge/Rust%20%2B%20C%2B%2B17-Win32%20%2F%20libdbus-242933?style=flat-square&labelColor=0D1117&logo=rust&logoColor=F2F4F8" alt="Rust + C++17" />
  <img src="https://img.shields.io/badge/Idle%20RAM-4.23%20MB%20WS-242933?style=flat-square&labelColor=0D1117" alt="4.23 MB Idle WS" />
  <img src="https://img.shields.io/badge/Tests-17%20Rust%20%2B%20C%2B%2B-242933?style=flat-square&labelColor=0D1117" alt="17 Rust + C++ Tests" />
  <img src="https://img.shields.io/badge/Provenance-SHA256%20%2B%20Attested-161B22?style=flat-square&labelColor=0D1117" alt="SHA256 + Attested" />
  <img src="https://img.shields.io/badge/License-MIT-161B22?style=flat-square&labelColor=0D1117" alt="MIT License" />
</p>

<p align="center">
  Tiny native system-tray and CLI battery monitor for wireless mice, keyboards, and headphones — replacing bloated vendor suites with <strong>one icon per device kind</strong>, <strong>~4.2 MB RAM</strong>, and <strong>zero runtime dependencies</strong>.
</p>

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## CLI & Footprint Showcase

<p align="center">
  <img src="./assets/cli-preview.svg" alt="batt-tray verified Windows --json, --device, and --watch terminal preview" width="100%" />
</p>

<p align="center">
  <em>Real verified Windows output from <code>batt-tray-win-cpp.exe</code> and <code>batt-tray-win-rust.exe</code> alongside idle Windows 11 memory measurements (<code>4.23 MB</code> working set, <code>273 KB</code> static binary).</em>
</p>

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Dual-Implementation Architecture

```mermaid
flowchart LR
    WIN["Win32 PnP / BLE GATT / Vendor HID"] --> CONTRACT["Shared JSON & Slot Filter Contract"]
    NIX["Linux UPower / BlueZ / Apple BLE"] --> CONTRACT
    CONTRACT --> RUST["Rust Binary (batt-tray-win-rust / linux-rust)"]
    CONTRACT --> CPP["C++17 Binary (batt-tray-win-cpp / linux-cpp)"]
    RUST --> TRAY["Silent Tray (GDI/D2D · libdbus SNI)"]
    RUST --> CLI["CLI Output (--json / --watch / --device)"]
    CPP --> TRAY
    CPP --> CLI
```

- **Windows (`windows/cpp`, `windows/rust`):** `NOTIFYICONDATA` icons rendered with GDI/D2D; reads `DEVPKEY_Bluetooth_Battery`, BLE GATT (`0x180F`/`0x2A19`), Logitech HID++ 2.0, Razer (`razer91`), CompX17, and CompX20, plus custom `%LOCALAPPDATA%\BattTray\devices.tsv` mappings.
- **Linux (`linux/cpp`, `linux/rust`):** Raw `libdbus` implementing `org.kde.StatusNotifierItem` + `com.canonical.dbusmenu` (zero GTK/Qt) across KDE, GNOME AppIndicator, Waybar/Hyprland/Sway, and XFCE.
- **Low-battery & history hygiene:** Alerts at `<=15%` / `<=5%` (mutable in menu/session); disconnected slots persist in plaintext history (`history.tsv`) and can be hidden or dropped from the tray menu.

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Deep-Dives

<details>
<summary><strong>CLI Flags Reference (Windows Snapshot &amp; Linux Daemon Flags)</strong></summary>

### Windows CLI &amp; scripting (`batt-tray-win-cpp.exe` / `batt-tray-win-rust.exe`)

Launching with no arguments runs the silent tray instance. Snapshot/diagnostic flags execute in CLI mode without interfering with a running tray:

| Flag | Arguments | Behavior |
| :--- | :--- | :--- |
| `--json` | none | Print one UTF-8 JSON snapshot (`percent` is `null` when offline/unavailable) and exit. |
| `--watch` | `[seconds]` (`1–3600`, default `5`) | Stream text snapshots (or NDJSON when paired with `--json`) on an interval. |
| `--device` | `<filter>` | Case-insensitive substring match against slot (`mouse`, `keyboard`, `headphones`) or device name; requires `--json` or `--watch`. |
| `--dump-hid` | none | Inspect HID interfaces (`VID`/`PID`/usage pages) for custom `devices.tsv` mappings; cannot be combined with other flags. |

Invalid flag combinations exit with status `2` before tray startup.

### Linux tray flags (`batt-tray-linux-cpp` / `batt-tray-linux-rust`)

| Flag | Behavior |
| :--- | :--- |
| `--hide-offline` | Keep disconnected devices in passive SNI state instead of hiding them. |
| `--no-notify` | Suppress low-battery desktop notifications. |
| `--airpods-ble` | Opt in to unpaired Apple Continuity BLE battery beacons (`0x004C`). |
| `--demo` | Run with synthetic mouse/keyboard/headphones fixtures without touching hardware or D-Bus. |

</details>

<details>
<summary><strong>JSON Schema Specification &amp; Privacy Guarantees</strong></summary>

```json
{
  "devices": [
    {
      "slot": "mouse",
      "name": "ATK Mouse 8K Dongle",
      "percent": 55,
      "online": true,
      "charging": false
    },
    {
      "slot": "keyboard",
      "name": "2.4G Wireless Receiver",
      "percent": 100,
      "online": true,
      "charging": false
    },
    {
      "slot": "headphones",
      "name": "",
      "percent": null,
      "online": false,
      "charging": false
    }
  ]
}
```

| Field | Type | Contract |
| :--- | :--- | :--- |
| `slot` | `"mouse" \| "keyboard" \| "headphones"` | Canonical device slot identifier. |
| `name` | `string` | Sanitized display name (`""` when slot is offline). |
| `percent` | `integer (0–100) \| null` | Battery percentage when `online` and valid; `null` otherwise. |
| `online` | `boolean` | Whether an active/connected device was resolved. |
| `charging` | `boolean` | Charging indicator reported by the active backend. |

*Internal device keys, Windows container IDs, and Bluetooth MAC addresses are intentionally omitted from CLI JSON output.*

</details>

<details>
<summary><strong>Memory Footprint, Cross-Platform Build &amp; Release Provenance</strong></summary>

### Measured footprint (Windows 11 x64 `10.0.26300`, idle tray, 0 devices)

| Binary | OS | Working Set | Private Bytes | Binary Size |
| :--- | :--- | :--- | :--- | :--- |
| `batt-tray-win-rust.exe` | Windows 11 x64 | **4.23 MB** | `2.98 MB` | `273 KB` (`280,064 B`) |
| `batt-tray-win-cpp.exe` | Windows | _pending measurement_ | _pending_ | _pending_ |
| `batt-tray-linux-cpp` / `rust` | Linux | _pending Linux measurement_ | — | _pending_ |

### Cross-platform builds &amp; unit tests

```powershell
# Windows (MSVC + Cargo -> dist\batt-tray-win-*.exe)
build.bat
```

```bash
# Linux (Debian/Ubuntu)
sudo apt install g++ pkg-config libdbus-1-dev   # plus cargo for batt-tray-linux-rust
./linux/build.sh [output-dir]
```

```bash
# Linux systemd user unit
mkdir -p ~/.local/bin
cp dist/batt-tray-linux-cpp ~/.local/bin/batt-tray
cp linux/batt-tray.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now batt-tray
```

### Release verification (`v*` tag builds)

Every tagged release publishes all four binaries with `SHA256SUMS.txt` and GitHub build provenance attestation:

```bash
sha256sum -c SHA256SUMS.txt
gh attestation verify batt-tray-win-rust.exe -R fawk-qp/batt-tray
```

</details>

<details>
<summary><strong>Supported Hardware &amp; Custom HID Mapping (<code>devices.tsv</code>)</strong></summary>

| Vendor / Stack | Protocol | Supported Models / Sources |
| :--- | :--- | :--- |
| **Generic OS** | Win32 / BlueZ / UPower | `DEVPKEY_Bluetooth_Battery`, BLE GATT `0x180F`/`0x2A19`, `hidpp_battery_*` sysfs, Apple Continuity BLE `0x004C` |
| **Razer** | `razer91` | Viper V2/V3 Pro, DeathAdder V3 Pro, Basilisk V3 Pro, Cobra Pro, Naga V2 Pro, HyperSpeed V3, Ultimate, Orochi V2, BlackWidow V3 Pro |
| **CompX17** | `compx17` | VGN Dragonfly F1 Pro, VGN F2 Pro Max, VXE R1 Pro Max / SE+, VXE MAD R, ATK F1/A9/X1 Ultimate, Zaopin Z2 Mini, Scyrox V8, Dareu A950 |
| **CompX20** | `compx20` | Aula F75 |
| **Logitech** | `hidpp` | HID++ 2.0 Bolt / Unifying wireless peripherals |

Custom VID/PID overrides live in `%LOCALAPPDATA%\BattTray\devices.tsv` (see `packaging/devices.example.tsv`; discover interfaces with `--dump-hid`).

</details>

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Quick Start

```powershell
# Windows (Scoop)
scoop bucket add batt-tray https://github.com/fawk-qp/batt-tray
scoop install batt-tray/batt-tray

# Run CLI snapshot or silent tray
batt-tray-win-rust.exe --json
```

MIT License · See [`LICENSE`](LICENSE) · Author: **Radim** ([`@fawk-qp`](https://github.com/fawk-qp))
