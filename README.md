# Desktop Link Scanner

Rest the mouse on a link, or press a hotkey, and see whether VirusTotal flags it. A small Windows tray app written in Rust: one 0.8 MB exe, no installer.

![The five results: safe, suspicious, dangerous, checking, never seen](docs/states.png)

| Result | Meaning |
| --- | --- |
| Checking... (animated dots) | Waiting for VirusTotal |
| Safe (green) | No engine flagged it |
| Suspicious (orange) | Some engines flagged it |
| DANGEROUS (red) | Two or more engines say malicious |
| Never seen (grey `?`) | VirusTotal has no data on this link. Not proven safe |

## Use

1. Download `DesktopLinkScanner-windows.zip` from [Releases](https://github.com/lordinek/desktop-link-scanner/releases), extract it and run `DesktopLinkScanner.exe`.
2. Paste your free [VirusTotal API key](https://www.virustotal.com/gui/my-apikey) and press **Save**.
3. Rest the mouse on a link, or press `Ctrl+Alt+L`.

![Settings window](docs/window.png)

Tick **Small dot instead of the bubble** to get only a coloured dot next to the cursor. Errors such as a missing key still show as a bubble.

The close button hides the window; the app keeps running in the tray. Quit from the tray icon. Only one copy can run at a time.

Only the link address is sent to VirusTotal. A free key allows 4 checks per minute. Results are cached for 24 hours. Settings and key live in `%APPDATA%\DesktopLinkScanner\config.json`. To change the hotkey, edit `"hotkey"` there (for example `"ctrl+alt+k"` or `"ctrl+shift+f9"`) and restart the app.

## Why Rust

This app began as a Python version (tkinter, PyInstaller). I rewrote it in Rust and measured both on the same Windows 11 PC:

| | Python version | Rust version |
| --- | --- | --- |
| Start until the window is visible | 0.65 to 0.92 s | 0.06 to 0.07 s |
| Private memory, idle in tray | 42 MB | 2.7 MB |
| CPU, idle in tray (30 s) | about 0.26 % of one core | 0.00 s used |
| Size on disk | 43 MB folder | 0.8 MB exe |

These are single-machine numbers, not a benchmark suite. CPU while you are actively hovering was not measured. The time to get a verdict is mostly the VirusTotal request, so it is the same in both versions.

## Antivirus warnings

The exe is not code-signed. [3 of 69 engines on VirusTotal](https://www.virustotal.com/gui/file/804d9619b067a2040efbbe5731fcaf982fb9a91088e024cd93f5f7f0f228b6d9) flag it (Cylance, CrowdStrike, Trapmine), all with machine-learning verdicts. SmartScreen may warn too (More info, then Run anyway). The full source is in this repo.

## Build

```
cargo build --release
```

The exe appears at `target\release\DesktopLinkScanner.exe`. It was built and tested with the `x86_64-pc-windows-gnu` toolchain.
