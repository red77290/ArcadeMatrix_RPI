# Media Management, Web UI, Advanced Installation & Configuration

🇬🇧 English | 🇫🇷 [Français](MEDIA_AND_CUSTOMIZATION_FR.md) | 🇪🇸 [Español](MEDIA_AND_CUSTOMIZATION_ES.md)

## Table of Contents

- [🎨 Media Management](#-media-management)
- [🕸️ Web UI](#-web-ui)
- [📂 Managing Media (GIFs and MUGEN Sprites)](#-managing-media-gifs-and-mugen-sprites)
- [🛠️ Advanced Installation](#-advanced-installation)
- [⚙️ Advanced Configuration (config.json)](#-advanced-configuration-configjson)

---

## 🎨 Media Management

The pre-compiled image features a dedicated **DATA partition** formatted as exFAT. This means you can plug your SD card directly into your Windows or Mac computer to drag-and-drop your files without needing SSH or FTP!

### Sprites & GIFs
* **`/fighters_32/`** or **`/fighters_64/`**: Put your `.fgt` sprites here (See MUGEN Sprites section below).
* **`/gifs/`**: Drop your `.gif` loops in folders inside here.
The Web UI will automatically scan these folders and let you check the ones you want to play!

### Fonts
* **`/fonts/`**: Drop your `.ttf`, `.otf`, or `.bdf` files here. 
By default, the project ships with `PressStart2P.ttf`, `VT323.ttf`, and `DotGothic16.ttf`.

---

## 🕸️ Web UI
Navigate to `http://<YOUR_PI_IP>:8080/` to access the Control Panel.

The interface is aligned with the ESP32 version, offering Dashboard controls, Playlist selection, Clock configuration, Showcase Server settings, and MQTT settings, with added controls for **Gradients** and **Unlimited Sizes**.

---

## 📂 Managing Media (GIFs and MUGEN Sprites)

### Adding GIFs
Simply drop any standard `.gif` files into the `gifs/` directory:
```text
ArcadeMatrix_RPi/
└── gifs/
    ├── mario_run.gif
    ├── sonic_wait.gif
    └── ...
```

### Adding MUGEN Sprites
To achieve perfect 60fps performance and exact "virtual ground" alignments across massive character rosters, the Fighter engine uses pre-processed `.fgt` files along with `index.json` / `index.txt` manifests.

> 💡 **Ready-to-Use Packs (No Python Required):** Download **[⬇️ `fighters_32_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_32_rpi.zip)** (`64×32`, `128×32` & vertical TATE) or **[⬇️ `fighters_64_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_64_rpi.zip)** (`128×64` & `256×64` HD) and extract directly to the root of your **DATA** partition (`DATA:/fighters_32/` or `DATA:/fighters_64/`).

**Want to convert your own MUGEN characters? (Do not drop raw images directly!)**
Download **[`ArcadeMatrix-tools.zip`](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip)** (no need to download the full source code) and use `mugen_extractor/mugen_extractor.py` (also located in `../tools/mugen_extractor/` in the repository) to process your MUGEN characters.

The extractor will read MUGEN `.sff` and `.air` files, calculate the perfect bounding boxes to prevent animation jittering, and export optimized `.fgt` files directly into your `fighters_32/` and `fighters_64/` folders.

Please refer to `../tools/mugen_extractor/README.md` for full instructions on how to add more MUGEN characters!

---

## 🛠️ Advanced Installation

### Option 2: Manual Installation
If you prefer to install it manually on a fresh **Raspberry Pi OS Lite (64-bit)**:
Once logged into your Raspberry Pi via SSH:

```bash
curl -sSL https://raw.githubusercontent.com/red77290/ArcadeMatrix_RPI/main/autoInstall.sh | bash
```
*(If the repository is private, you will need to `git clone` manually first and run `./autoInstall.sh` from inside the folder).*

The script will automatically:
1. Install Rust, Actix-web, image-rs, and `build-essential`.
2. Download and compile the `hzeller/rpi-rgb-led-matrix` driver.
3. Setup `systemd` to automatically start ArcadeMatrix on boot.

### Option 3: Smart Deploy via Computer
If you want to compile the application on your own computer (much faster) and automatically deploy it to the Raspberry Pi, you can use the smart Docker-based deployment scripts.

**On macOS / Linux:**
```bash
bash scripts/deploy.sh --ip <PI_IP> --user <PI_USER> --pass <PI_PASS>
# Example: bash scripts/deploy.sh --ip 192.168.1.177 --user pi --pass raspberry
```

**On Windows (PowerShell):**
```powershell
.\scripts\deploy.ps1 -Ip "192.168.1.177" -User "pi" -Pass "raspberry"
```
*The script will auto-detect your Pi's architecture, compile the binary via Docker, stop the remote service, upload the file, and restart the application.*

---

## ⚙️ Advanced Configuration (config.json)

If you prefer to edit settings manually instead of using the Web UI, you can directly edit the `config.json` file located on the **DATA** partition of your SD Card. This is especially useful for setting up Wi-Fi before the first boot.

> ℹ️ ArcadeMatrix uses a single structured **`config.json`** (the legacy `conf.ini` format has been removed). The file is **self-healing**: any missing key is recreated with its default on boot, so a partial hand-edit is always safe.

```json
{
  "matrix": { "width": 64, "height": 32, "chain_length": 1, "mapping": "adafruit-hat",
              "rgb_sequence": "RGB", "slowdown": 2, "disable_hardware_pulsing": false },
  "wifi":   { "ssid": "YourNetwork", "password": "YourPassword", "configured": false,
              "disable_internal": false },
  "mqtt":   { "enabled": false, "broker": "192.168.1.50", "port": 1883 },
  "showcase": { "server_url": "http://192.168.1.50:8080", "transport_mode": "mqtt_udp",
                "use_showcase_broker": true, "mqtt_broker_source": "global", "mqtt_custom_url": "" },
  "system": { "format_24h": true, "lang": "en", "night_mode_enabled": false,
              "turn_off_at": "23:00", "wake_up_at": "07:00", "night_brightness": 20 },
  "instances": [
    { "instance_id": "clock_main", "engine_id": "clock",
      "config": { "theme": "0", "font": "DotGothic16.ttf", "size": "16" } }
  ],
  "rotation": [ { "instance_id": "clock_main", "duration_sec": 30 } ],
  "api_auth_enabled": false,
  "api_token": ""
}
```

Key points:
* **`matrix`** — hardware driver (panel size, `mapping`, `rgb_sequence`, `slowdown`, `disable_hardware_pulsing`, ...). Editing it triggers an automatic restart.
* **`wifi`** — set `configured: false` to force a (re)connection attempt on the next boot (auto-set back to `true` on success). Use `disable_internal: true` with an external USB dongle.
* **`mqtt`** — Recalbox/Batocera marquee sync (see above).
* **`showcase`** — unified **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** server connection shared by `retro_games`, `movie_showcase`, `series_showcase`, and `anime_showcase`.
* **`system`** — timezone, language, 24h format, and the Night/Standby schedule (`night_brightness: 0` fully turns the panel off).
* **`instances` / `rotation`** — each engine is a self-contained *instance*; `rotation` decides the display order and per-slot `duration_sec`. Editing an instance from the Web UI applies **live, without a restart**.
* **`api_auth_enabled` / `api_token`** — when enabled, sensitive endpoints require the `X-API-Token` header (see the API note below).

👉 **Full field-by-field reference:** [docs/CONFIGURATION.md](CONFIGURATION.md).

### 🔒 API Authentication
`api_auth_enabled` is `false` by default so the bundled Web UI works out of the box. Set it to `true` (and copy the auto-generated `api_token`) to require the `X-API-Token` header on sensitive endpoints such as `/api/wifi`, `/api/mqtt/install`, `/api/system/reboot`, and `/api/system/shutdown`. Enable it whenever the device is reachable beyond a trusted LAN.
