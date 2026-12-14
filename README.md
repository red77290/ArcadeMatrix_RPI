# ArcadeMatrix RPi 🍓👾

🇬🇧 English | 🇫🇷 [Français](README_FR.md) | 🇪🇸 [Español](README_ES.md)

[![Raspberry Pi Web Portal](https://img.shields.io/badge/Web%20Portal-SD%20Images%20%26%20Guide-00E5FF?style=for-the-badge&logo=raspberrypi&logoColor=black)](https://red77290.github.io/ArcadeMatrix_RPI/)
[![Telegram Community](https://img.shields.io/badge/Telegram-Community-2CA5E0?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/+DrSdAO8UMUViNmE0)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

📺 **Video Demo:** https://youtu.be/vAK880Io8yo?si=KSieTymlE7fLyZQs

Native **Rust** implementation of **ArcadeMatrix** for **Raspberry Pi** (Pi Zero / 1 / 2 / 3 / 4 / Zero 2 W) driving **HUB75** RGB LED matrices via Adafruit HAT, Joy-IT, or custom wiring at 60 FPS.

> [!IMPORTANT]
> ### 🚀 First time here? Start on the ArcadeMatrix RPi Web Portal
> Ready-to-flash SD images, illustrated guide, and release tracking live in one place:
>
> 👉 **[🌐 Open the Web Portal (`red77290.github.io/ArcadeMatrix_RPI`)](https://red77290.github.io/ArcadeMatrix_RPI/)** — **SD Images & Auto-Installer** · **Beginner Guide** · **Visual Changelog** · **Fleet Stats**
>
> 👉 **[📖 Read the Quick Start Guide (`docs/QUICKSTART.md`)](docs/QUICKSTART.md)** — Flashing MicroSD, `DATA` USB drive (Windows/macOS), Wi-Fi setup, OTA updates, and companion tools.

---

## Table of Contents

- [Quick Start: Pre-compiled Image (Recommended)](#quick-start-pre-compiled-image-recommended)
- [Built-in Engines & Retro Clocks](#built-in-engines--retro-clocks)
- [Optional Ecosystem](#optional-ecosystem)
- [Documentation Index](#documentation-index)
- [Acknowledgments, Support & License](#acknowledgments-support--license)

---

## Quick Start: Pre-compiled Image (Recommended)

| Pack | Recommended for | Download |
| :--- | :--- | :--- |
| **64-bit Image (`aarch64`)** | Raspberry Pi 3, 4, 5*, Zero 2 W | [⬇️ Download 64-bit Image](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_aarch64.img.xz) |
| **32-bit Image (`armhf`)** | Raspberry Pi 1, 2, Zero (all models) | [⬇️ Download 32-bit Image](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_armhf.img.xz) |
| **Companion Tools (`ArcadeMatrix-tools.zip`)** | Recalbox/Batocera/RetroPie sync, MUGEN extractor & Home Assistant | [⬇️ Download Tools](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip) |

> [!NOTE]
> **MicroSD card: `16 GB` true minimum (`>= 15.1 GB`) — `32 GB` strongly recommended.** *(⚠️ On Raspberry Pi 5, `rpi-rgb-led-matrix` does not natively support the RP1 GPIO chip: an active Pi 5 adapter board is required — see [Hardware & Wi-Fi](docs/HARDWARE_AND_WIFI.md)).*

1. **Flash the `.img.xz` directly** using **[Raspberry Pi Imager](https://www.raspberrypi.com/software/)** *(answer **"No"** to OS customization)* or **[Balena Etcher](https://etcher.balena.io/)**.
2. **Unplug and reinsert the SD card** on your PC/Mac: a **`DATA`** (exFAT) USB drive appears *(click **Cancel** if Windows offers to format the Linux partition — see [Windows `DATA` drive troubleshooting](docs/QUICKSTART.md))*.
3. **Edit `config.json`** on the **`DATA`** drive to set your Wi-Fi (`ssid` / `password`) and matrix size.
4. **Insert the SD card into your Raspberry Pi and power on**: the IP displays for 5 seconds on the matrix; open **`http://<IP>:8080`** to control everything (including OTA updates).

---

## Built-in Engines & Retro Clocks

### Retro Game Clocks Preview

| Metal Slug | Castlevania | Super Mario Bros | Pac-Man |
| :---: | :---: | :---: | :---: |
| ![Metal Slug](docs/assets/clocks/poster_metal_slug.png) | ![Castlevania](docs/assets/clocks/poster_castlevania.png) | ![Super Mario Bros](docs/assets/clocks/poster_super_mario.png) | ![Pac-Man](docs/assets/clocks/poster_pacman.png) |

👉 **[View the full gallery of 10 retro clocks (`docs/CLOCKS_GALLERY.md`)](docs/CLOCKS_GALLERY.md)**

### Engine Catalog

| Engine / ID | Hardware Simulation | Description & Key Features |
| :--- | :---: | :--- |
| **Desk Master Dashboard**<br>`dashboard` | <img src="docs/assets/engines/engine_dashboard.png" width="240" alt="Dashboard Engine"> | Complete horizontal desk deck with handcrafted analog watch dial, smooth sweeping second hand, world clocks, live OpenWeatherMap weather, and live Binance cryptos & Yahoo Finance stocks ticker. |
| **Retro Game Clock**<br>`clock` | <img src="docs/assets/engines/engine_clock.png" width="240" alt="Retro Clock"><br><br>[👉 **View 10+ Retro Clocks Showcase ➔**](docs/CLOCKS_GALLERY.md) | Signature animated retro arcade and console clocks (Metal Slug, Castlevania, Mario, Mega Man, Sonic, Pokédex, Pac-Man, Tetris, World Clock, Matrix Rain...) with 100% bit-perfect sprites. |
| **M.U.G.E.N Arcade Fighters**<br>`fighter` *(Transverse Overlay)* | <img src="docs/assets/engines/engine_fighter.png" width="240" alt="Fighter Engine"> | Transverse overlay renderer (`system.idle_fighter_enabled`, not a standalone rotation engine ID) bringing authentic retro fighting game sprites (Street Fighter, King of Fighters, etc.) with real-time healthbars, custom stages, and autonomous CPU battles over clocks and dates. |
| **Spotify Now Playing**<br>`spotify` | <img src="docs/assets/engines/engine_spotify.png" width="240" alt="Spotify Engine"> | Real-time track display with full-color album artwork, scrolling artist/title, animated mini equalizer bars, and track progress. |
| **Google Cast & Nest**<br>`google_cast` | <img src="docs/assets/engines/engine_googlecast.png" width="240" alt="Google Cast Engine"> | Automatic mDNS discovery of Google Home / Nest Audio devices with live streaming media artwork, volume, and playback progress. |
| **Crypto Ticker & Chart**<br>`crypto` | <img src="docs/assets/engines/engine_crypto.png" width="240" alt="Crypto Engine"> | Live Binance / CoinGecko prices, 24h change badge, and real-time historical sparkline charts with smart TTL caching. |
| **Stock Market Ticker**<br>`stock` | <img src="docs/assets/engines/engine_stock.png" width="240" alt="Stock Engine"> | Real-time quotes from Yahoo Finance, 1D % badges, and intraday sparkline area charts for NASDAQ/S&P stocks and ETFs. |
| **Weather Forecast**<br>`weather` | <img src="docs/assets/engines/engine_weather.png" width="240" alt="Weather Engine"> | Live outdoor conditions, high/low temperatures, humidity, wind, and animated retro icons via OpenWeatherMap & Open-Meteo. |
| **System Telemetry HUD**<br>`system_info` | <img src="docs/assets/engines/engine_sysinfo.png" width="240" alt="SysInfo Engine"> | Real-time dual-column monitor of Raspberry Pi CPU usage (%), RAM (%), SoC hardware temperature (°C/°F), and system Uptime with vibrant gauge bars. |
| **Live News Ticker**<br>`gnews` | <img src="docs/assets/engines/engine_gnews.png" width="240" alt="GNews Engine"> | Real-time breaking headlines with topic pills (`[TECH]`, `[WORLD]`, `[BIZ]`), live pulsing red beacon, and smooth sub-pixel scrolling ticker. |
| **Home Assistant & MQTT**<br>`mqttdata` | <img src="docs/assets/engines/engine_mqttdata.png" width="240" alt="MQTT Data Engine"> | Stream Home Assistant dashboards, sensor values, 24h historical charts, and local weather via MQTT with ready-to-use blueprints. |
| **Animated GIF Player**<br>`gifs` | <img src="docs/assets/engines/engine_gif.png" width="240" alt="GIF Engine"> | Smooth 60 FPS playback of retro animations, folders, and network playlists with zero-copy row span presentation. |
| **Scrolling Text Banner**<br>`message` | <img src="docs/assets/engines/engine_message.png" width="240" alt="Message Engine"> | Customizable dot-matrix marquee signs with glowing amber typography, multiple scroll directions, and REST API triggers. |
| **Arcade Cabinet Marquee**<br>`marquee` | <img src="docs/assets/engines/engine_marquee.png" width="240" alt="Marquee Engine"> | Displays official illuminated arcade marquees via Pixelcade integration for Batocera, Recalbox, and RetroPie gaming setups. |
| **Retro Games Showcase**<br>`retro_games` | <img src="docs/assets/engines/engine_retrogames.png" width="240" alt="Retro Games Showcase Engine"> | Streams authentic retro console & arcade box art, metadata badges, localized synopses, and 30 FPS RGB565 gameplay videos.<br>✨ **Powered by the [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase) companion app** on your LAN (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, launch & run). |
| **Movie Showcase**<br>`movie_showcase` | <img src="docs/assets/engines/engine_movieshowcase.png" width="240" alt="Movie Showcase Engine"> | Cinema poster & trailer showcase streaming TMDB/TVDB movie posters, ratings, localized synopses, and 30 FPS RGB565 trailers.<br>✨ **Powered by the [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase) companion app** on your LAN (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, launch & run). |
| **Series Showcase**<br>`series_showcase` | <img src="docs/assets/engines/engine_seriesshowcase.png" width="240" alt="Series Showcase Engine"> | TV series showcase displaying show posters, release year, star ratings, localized synopses, and 30 FPS RGB565 trailer streams.<br>✨ **Powered by the [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase) companion app** on your LAN (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, launch & run). |
| **Anime Showcase**<br>`anime_showcase` | <img src="docs/assets/engines/engine_animeshowcase.png" width="240" alt="Anime Showcase Engine"> | Anime & manga showcase powered by AniList/Jikan/Kitsu metadata with cover art, localized synopses, and 30 FPS RGB565 video previews.<br>✨ **Powered by the [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase) companion app** on your LAN (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, launch & run). |
| **Calendar & Date**<br>`date` | <img src="docs/assets/engines/engine_date.png" width="240" alt="Date Engine"> | Large arcade-styled date with 3D Capcom/Nintendo drop shadows, multi-language support (EN, FR, ES), and NTP synchronization. |
| **Smart Agenda (iCal / .ics)**<br>`agenda` | <img src="docs/assets/engines/engine_agenda.png" width="240" alt="Agenda Engine"> | Dual-calendar RFC 5545 `.ics` / `webcal://` synchronization (Google, Apple iCloud, Outlook, Nextcloud) with persistent SD binary cache (`agenda_<id>.bin`), contextual arcade pixel-art icons, imminent countdown alerts, and sleeping Metool `FREE PLAY` chill mode. |
| **High Scores & RetroAchievements**<br>`sync_celebration` | <img src="docs/assets/engines/engine_sync_celebration.png" width="240" alt="Sync Celebration Engine"> | Live arcade `Hall of Fame` high score podiums, RPG-style `RetroAchievements` XP bars, and preemptive 60 FPS `Q8.8` fireworks + system-matched hero celebrations (`Priority 55`) when unlocking achievements or beating a Top 3 arcade record on Recalbox, Batocera, or RetroPie. |
| **Vintage Arcade Sign (`VSG1`)**<br>`sign` | **60 FPS Real-Time Vector & 3D Neon/Fiber** | Dual-mode 60 FPS `VSG1` vector signage engine (multi-instance rotation + dedicated `🪧 Signs` max-priority DMD preemption studio `Priority 95`) reproducing iconic arcade & publisher signs (Sega, Nintendo, Mikado, Taito, Cave, Capcom, SNK, PlayStation, Xbox...) with monolithic 3D extrusion (`spin360`, `gimbal`, `cube4`), dichroic fiber-optic color wheels, starter ballast gas neon glow, and 1-click GitHub catalog sync.<br>✨ **Design & export custom `.vsg` signs in [ArcadeMatrix Sign Studio](https://red77290.github.io/arcadematrix_sign_studio/)**. |

> [!NOTE]
> **Hardware Rendering Notice:** The engine preview displays and clock showcase posters shown in this documentation are high-fidelity software simulations designed to illustrate visual layouts, animations, and telemetry widgets. Actual hardware rendering on a physical HUB75 LED matrix panel may differ depending on LED pitch, optical acrylic diffusion, viewing distance, and ambient brightness.

---

## Optional Ecosystem

- **🪧 [ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)**: browser-based SVG-to-`VSG1` vector sign creator & 60 FPS light-physics simulator ([open live studio](https://red77290.github.io/arcadematrix_sign_studio/)) with direct 1-click catalog sync to Raspberry Pi, ESP32, and ESP32-S3.
- **🎬 [DMD Media Showcase](https://github.com/red77290/dmd_media_showcase)**: zero-config companion app (`.exe`, `.dmg`, Linux, Docker) streaming retro games, movies, TV series, and anime live (or exporting offline SD packs) without repeats.
- **🕹️ Recalbox, Batocera (`v33+`) & RetroPie**: instant `0 ms` Pixelcade marquees, In-Game Showcase (online or offline), High Scores, and RetroAchievements celebrations with 1-click install from the Web UI — **[Full guide (`docs/FRONTEND_SYNC.md`)](docs/FRONTEND_SYNC.md)**.
- **🏠 Home Assistant**: display sensors, 24h graphs, and weather via MQTT with ready-to-use blueprints — **[Home Assistant Guide (`docs/HOME_ASSISTANT.md`)](docs/HOME_ASSISTANT.md)**.

---

## Documentation Index

| What you are looking for | Documentation |
| :--- | :--- |
| **Flash the SD card, set up Wi-Fi & get started** | [Quick Start Guide (`docs/QUICKSTART.md`)](docs/QUICKSTART.md) · [RPi Web Portal](https://red77290.github.io/ArcadeMatrix_RPI/) |
| **Browse all 10 themed retro clocks** | [Clocks Gallery (`docs/CLOCKS_GALLERY.md`)](docs/CLOCKS_GALLERY.md) |
| **Add GIFs, MUGEN sprites, `.ttf` fonts, manual install / Docker Deploy** | [Media, Web UI & Advanced Install (`docs/MEDIA_AND_CUSTOMIZATION.md`)](docs/MEDIA_AND_CUSTOMIZATION.md) · [Tools (`tools/README.md`)](tools/README.md) |
| **Connect Recalbox / Batocera / RetroPie & DMD Media Showcase** | [Showcase & Console Integration (`docs/FRONTEND_SYNC.md`)](docs/FRONTEND_SYNC.md) |
| **Integrate Home Assistant (MQTT & blueprints)** | [Home Assistant Guide (`docs/HOME_ASSISTANT.md`)](docs/HOME_ASSISTANT.md) · [MQTT Contract (`docs/MQTT_DATA_CONTRACT.md`)](docs/MQTT_DATA_CONTRACT.md) |
| **Raspberry Pi compatibility (Pi 1–Pi 5), Wi-Fi / VHS lines, pipelines & OTA recovery** | [Hardware, Wi-Fi & Architecture (`docs/HARDWARE_AND_WIFI.md`)](docs/HARDWARE_AND_WIFI.md) |
| **Complete `config.json` reference & API authentication** | [Configuration Guide (`docs/CONFIGURATION.md`)](docs/CONFIGURATION.md) |
| **Build in Rust, dev workspace & deployment scripts** | [Dev Getting Started (`docs/GETTING_STARTED.md`)](docs/GETTING_STARTED.md) · [Scripts (`docs/SCRIPTS.md`)](docs/SCRIPTS.md) |
| **Rust architecture, ESP32 parity, OpenAPI, ADRs & contributing** | [Architecture (`docs/ARCHITECTURE.md`)](docs/ARCHITECTURE.md) · [ESP32 Parity (`docs/ARCHITECTURE_PARITY.md`)](docs/ARCHITECTURE_PARITY.md) · [Developer Guide (`docs/DEVELOPER.md`)](docs/DEVELOPER.md) · [OpenAPI (`docs/openapi.yaml`)](docs/openapi.yaml) · [Contributing (`CONTRIBUTING.md`)](CONTRIBUTING.md) |

---

## Acknowledgments, Support & License

### Acknowledgments

A huge thanks to the open-source community and the creators of the incredible libraries that power this project:
- **[rpi-rgb-led-matrix](https://github.com/hzeller/rpi-rgb-led-matrix)** by hzeller (and the Rust bindings by AidanWallace)
- **[Actix-web](https://github.com/actix/actix-web)** for the blazing fast web API
- **[image-rs](https://github.com/image-rs/image)** for image processing
- **[rumqttc](https://github.com/bytebeamio/rumqtt)** for MQTT support
- **[@TooncesToo](https://github.com/TooncesToo)** for implementing the network GIF library API, multi-file uploader, and Web UI file manager with dual-orientation support on both Raspberry Pi and ESP32.
- And the entire Rust community for creating such an amazing ecosystem (Tokio, Serde, reqwest, tracing, etc.)!

Special thanks to the **RPiTeam** for the awesome pack of 600 GIFs!

### Support the Project

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Buy%20Me%20a%20Coffee-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

If you enjoy this project and want to support its ongoing development, feel free to [buy me a coffee on Ko-fi](https://ko-fi.com/red1l). It is completely voluntary, no strings attached, and nothing expected in return — just a kind gesture that fuels motivation and testing on new hardware!

### License
This project is licensed under the **[MIT License](LICENSE)**.

**In short:** you are free to use, modify, distribute, and sublicense this software for any purpose, personal or commercial, provided that the original copyright notice and permission notice are preserved. See the full [LICENSE](LICENSE) file for details.
