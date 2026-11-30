---
name: Add wireless device support
about: Request battery support for a wireless mouse, keyboard, or headset
title: "[Device] "
labels: enhancement
---

## Device info
- **Brand & model:**
- **Category:** Mouse / Keyboard / Headset
- **Connection:** 2.4 GHz dongle / Bluetooth / USB cable

## HID dump (Windows)
1. Connect the device and make sure it is **awake** (move the mouse / press a key).
2. Run in PowerShell or Command Prompt:
   ```powershell
   .\batt-tray-win-rust.exe --dump-hid
   ```
   *(If installed via Scoop/Winget, use `batt-tray --dump-hid`. Output excludes serial numbers and device paths.)*
3. Paste the output below:
```text

```

## Optional: test with `devices.tsv`
If your device uses `hidpp`, `razer91`, `compx17`, or `compx20`, you can test it locally by adding a TAB-separated row to `%LOCALAPPDATA%\BattTray\devices.tsv` (open the folder via tray menu **Открыть папку настроек**; see `packaging/devices.example.tsv`).
