# Link Guard

Hover over any link, or press a hotkey, and Link Guard tells you if VirusTotal thinks it is dangerous. It sits in the system tray and uses almost no CPU.

![Link Guard checking three links: safe, dangerous, never seen](docs/link-guard-demo.gif)

| Verdict | Meaning |
| --- | --- |
| Checking... (grey, animated dots) | Asking VirusTotal, takes a moment. It turns green, orange or red when the answer arrives |
| Safe (green) | No engine flagged the link |
| Suspicious (orange) | Some engines flagged it |
| DANGEROUS (red) | Two or more engines say malicious |
| Never seen by VirusTotal (grey, `?`) | VirusTotal has no data on this link yet. Not dangerous, not proven safe. Be careful. In dot mode this is a hollow ring |

![Link Guard window](docs/link-guard-window.png)

## Use

1. Download `LinkGuard.exe` from the Releases page and run it.
2. Paste your free VirusTotal API key (the window has a link to get one) and press **Save**.
3. Put the mouse on a link and wait a moment, or press the hotkey (default `Ctrl+Alt+L`, changeable in the window).

Prefer something quieter? Turn on **Small dot instead of the bubble** in the window and you only get a small green, yellow or red dot next to the cursor. Errors such as a missing API key still show as a bubble.

![Small dot mode: a grey dot while checking, then green, red or grey](docs/link-guard-demo-dot.gif)

Closing the window does not quit the app. It keeps running in the system tray (near the clock). Right-click the tray icon to change the mode or quit.

Only the link address is sent to VirusTotal. A free key allows 4 checks per minute, and results are cached for 24 hours.

## Run from source

```
python -m venv venv
venv\Scripts\pip install pystray pillow uiautomation
venv\Scripts\python link_guard.py
```

## Build the exe

```
venv\Scripts\pip install pyinstaller
venv\Scripts\pyinstaller --onefile --noconsole --name LinkGuard --icon icon.ico link_guard.py
```

Settings and the API key are stored in `%APPDATA%\LinkGuard\config.json`.
