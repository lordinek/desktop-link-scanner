# Link Guard

Hover over a link, or press a hotkey, and Link Guard shows whether VirusTotal flags it. Windows tray app, very light on CPU.

![Link Guard checking three links: safe, dangerous, never seen](docs/link-guard-demo.gif)

| Verdict | Meaning |
| --- | --- |
| Checking... (animated dots) | Waiting for VirusTotal |
| Safe (green) | No engine flagged it |
| Suspicious (orange) | Some engines flagged it |
| DANGEROUS (red) | Two or more engines say malicious |
| Never seen (grey `?`) | VirusTotal has no data on this link. Not proven safe |

## Use

1. Download `LinkGuard-windows.zip` from [Releases](https://github.com/lordinek/link-guard/releases), extract it and run `LinkGuard\LinkGuard.exe`.
2. Paste your free VirusTotal API key and press **Save**.
3. Rest the mouse on a link, or press the hotkey (default `Ctrl+Alt+L`, changeable in the window).

![Link Guard window](docs/link-guard-window.png)

Turn on **Small dot instead of the bubble** to get just a coloured dot next to the cursor. Errors such as a missing key still show as a bubble.

![Small dot mode](docs/link-guard-demo-dot.gif)

The close button hides the window and Link Guard keeps running in the tray. Quit from the tray icon.

Only the link address is sent to VirusTotal. A free key allows 4 checks per minute. Results are cached for 24 hours. Settings and key are stored in `%APPDATA%\LinkGuard\config.json`.

## Antivirus warnings

The app is not code-signed, so a few engines flag it as a generic PyInstaller false positive: [3 of 69 on VirusTotal](https://www.virustotal.com/gui/file/5987ec255011b8937d2b72f46a7a6374f0288be3b6cb9905958b571eab1fb66f). SmartScreen may warn too (More info, then Run anyway). The source is `link_guard.py`.

## Build

```
python -m venv venv
venv\Scripts\pip install pystray pillow uiautomation pyinstaller
venv\Scripts\pyinstaller --onedir --noconsole --name LinkGuard --icon icon.ico link_guard.py
```

Run from source with `venv\Scripts\python link_guard.py`.
