<p align="center">
  <img src="./assets/banner.svg" alt="batt-tray v1.4.0 — Native Windows and Linux Peripheral Battery Monitor" width="100%" />
</p>

# batt-tray

batt-tray shows wireless mouse, keyboard, and headphone battery levels in the Windows or Linux tray, with one icon per device type.

<p align="center">
  <a href="https://github.com/fawk-qp/batt-tray/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/fawk-qp/batt-tray/build.yml?branch=main&style=flat-square&label=CI&labelColor=0B0E14&color=141A24" alt="CI" /></a>
  <img src="https://img.shields.io/badge/Rust%20%2B%20C%2B%2B17-Native-141A24?style=flat-square&labelColor=0B0E14&logo=rust&logoColor=F2F4F8" alt="Rust + C++17" />
  <img src="https://img.shields.io/badge/Win32%20%2F%20libdbus-HID%20%2B%20BLE-141A24?style=flat-square&labelColor=0B0E14&logo=bluetooth&logoColor=F2F4F8" alt="Win32 / libdbus HID + BLE" />
  <img src="https://img.shields.io/badge/Win%20x64-273.5%20KiB-141A24?style=flat-square&labelColor=0B0E14" alt="Win x64 273.5 KiB" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-141A24?style=flat-square&labelColor=0B0E14" alt="MIT license" /></a>
</p>

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

From a Windows build with CLI support, run this in PowerShell:

```powershell
$exe = ".\batt-tray-win-rust.exe"
& $exe --json --device mouse
```

Output from the Windows CI build of `1f32b07`, reformatted for readability:

```json
{
  "devices": [
    {
      "slot": "mouse",
      "name": "ATK Mouse 8K Dongle",
      "percent": 50,
      "online": true,
      "charging": false
    }
  ]
}
```

## Install

Download a binary from [Releases](https://github.com/fawk-qp/batt-tray/releases), or install the Windows Rust edition with Scoop:

```powershell
scoop bucket add batt-tray `
  https://github.com/fawk-qp/batt-tray
scoop install batt-tray/batt-tray
```

Run the binary without arguments to start the tray. The Windows CLI flags below were added after `v1.4.0`; [build from source](#build-and-test) to use them with this revision.

## Windows CLI

- `--json` prints one UTF-8 snapshot and exits.
- `--watch [seconds]` streams text snapshots (default `5`, range `1–3600`). Add `--json` for one JSON object per line.
- `--device <filter>` matches the slot or device name by case-insensitive substring. Use it with `--json` or `--watch`.
- `--dump-hid` lists HID interfaces for custom mappings. Run it on its own.

Invalid combinations exit with status `2`. JSON contains the slot, display name, percentage, connection state, and charging state. An offline slot has an empty name and a `null` percentage; an unavailable reading is also `null`. JSON omits internal device keys, Windows container IDs, and Bluetooth MAC addresses.

## Linux tray

Both Linux builds use `libdbus` and require a tray that supports StatusNotifierItem, such as KDE Plasma or GNOME with an AppIndicator extension. Neither build requires GTK or Qt.

- `--hide-offline` puts disconnected slots in the passive state, so the tray host can hide them.
- `--no-notify` turns off low-battery notifications.
- `--airpods-ble` enables reads from unpaired Apple Continuity BLE beacons.
- `--demo` uses sample devices and skips hardware scans and the system D-Bus connection.

To start the C++ build at login with systemd:

```bash
mkdir -p ~/.local/bin ~/.config/systemd/user
cp dist/batt-tray-linux-cpp ~/.local/bin/batt-tray
cp linux/batt-tray.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now batt-tray
```

## Supported devices

- **Windows:** Bluetooth PnP and BLE battery readings, plus Logitech HID++ 2.0, Razer (`razer91`), CompX17, and CompX20 HID protocols.
- **Linux:** UPower, BlueZ, Logitech HID++ sysfs readings, and opt-in Apple BLE readings.

<details>
<summary>Windows HID examples and mappings</summary>

- **Logitech (`hidpp`):** Bolt and Unifying wireless peripherals.
- **Razer (`razer91`):** Viper V2/V3 Pro, DeathAdder V3 Pro, Basilisk V3 Pro, Naga V2 Pro, HyperSpeed V3, Ultimate, Orochi V2, and BlackWidow V3 Pro.
- **CompX17 (`compx17`):** VGN Dragonfly F1 Pro and F2 Pro Max, VXE R1 Pro Max / SE+ and MAD R, ATK F1/A9/X1 Ultimate, Zaopin Z2 Mini, Scyrox V8, and Dareu A950.
- **CompX20 (`compx20`):** Aula F75.

Use `--dump-hid` to find VID/PID values and [the example TSV](packaging/devices.example.tsv) to add a mapping in `%LOCALAPPDATA%\BattTray\devices.tsv`.

</details>

The tray warns at 15% and again at 5%. Disconnected devices are kept in local `history.tsv`; you can hide or remove them from the tray menu.

<p align="center">
  <img src="./assets/divider.svg" alt="" width="100%" />
</p>

## Build and test

**Windows** (MSVC developer prompt and Rust):

```bat
build.bat
cd windows\rust
cargo test -q
```

**Linux** (Debian/Ubuntu and Rust):

```bash
sudo apt install g++ pkg-config libdbus-1-dev
./linux/build.sh
cd linux/rust
cargo test -q
```

[CI](.github/workflows/build.yml) runs 17 Rust tests and 8 C++ checks on Windows, and 2 Rust tests and 3 C++ checks on Linux. Each platform has a separate C++ test executable; Cargo runs only the Rust tests.

## Release verification

Tagged builds publish SHA-256 checksums and GitHub build attestations:

```bash
sha256sum -c SHA256SUMS.txt
gh attestation verify batt-tray-win-rust.exe \
  -R fawk-qp/batt-tray
```

The Windows x64 Rust release binary is **280,064 bytes (273.5 KiB)** in [`v1.4.0`](https://github.com/fawk-qp/batt-tray/releases/tag/v1.4.0), verified against the downloaded asset and its release checksum. This size is for the tagged Cargo release build, not a build with the newer CLI flags.

[MIT license](LICENSE) · Radim ([`fawk-qp`](https://github.com/fawk-qp))
