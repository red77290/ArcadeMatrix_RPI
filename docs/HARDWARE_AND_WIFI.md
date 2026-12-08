# Hardware Requirements, Wi-Fi (VHS Lines) & Architecture Highlights

🇬🇧 English | 🇫🇷 [Français](HARDWARE_AND_WIFI_FR.md) | 🇪🇸 [Español](HARDWARE_AND_WIFI_ES.md)

## Table of Contents

- [🚀 Hardware Requirements & Compatibility](#-hardware-requirements--compatibility)
- [⚠️ Hardware Warning: Wi-Fi & Interference (VHS Lines)](#-hardware-warning-wi-fi--interference-vhs-lines)
- [🔧 Matrix Configuration](#-matrix-configuration)
- [🌟 Core Architecture Highlights (RPi Exclusives & ESP32 Alignment)](#-core-architecture-highlights-rpi-exclusives--esp32-alignment)

---

## 🚀 Hardware Requirements & Compatibility

Thanks to the native Rust implementation (~5 MB binary, bounded ~80–150 MB RSS runtime footprint with automatic 200/260 MB watchdog recycling, and 0% idle CPU overhead), **ArcadeMatrix fully supports Raspberry Pi hardware without stutter or dropped frames**:

1. **Raspberry Pi**: 
   - **Legacy / Single-Core**: Pi 1 (B, B+, A+), Pi Zero, Pi Zero W *(Fully supported with zero lag thanks to Rust!)*
   - **Multi-Core**: Pi 2, Pi 3, Pi 4, Pi Zero 2 W *(Recommended)*
   - *(⚠️ **Pi 5 Warning**: The hzeller rgb-led-matrix library does NOT support the Pi 5 natively via GPIO due to the new RP1 chip. You must use an active adapter board for Pi 5!).*
2. **RGB LED Matrix**: HUB75 panels (e.g., 64x64, 128x32, 256x64).
3. **Adafruit RGB Matrix HAT** (or Joy-IT, or custom wiring).
4. **MicroSD Card** (16GB or larger recommended for the Pre-compiled Image).

---

## ⚠️ Hardware Warning: Wi-Fi & Interference (VHS Lines)

Raspberry Pis (especially Pi 3 and Zero W) share their internal Wi-Fi bus clock with the **PWM/PCM** hardware controller used by the LED matrix. 

When driving large matrices (like **256x64**), the DMA controller must push massive amounts of data to the GPIO pins. If hardware pulsing is enabled (`disable_hardware_pulsing = false`), this creates intense DMA bandwidth saturation that **starves the internal SDIO Wi-Fi chip**, causing severe packet loss, lag, and disconnections.

While an unstable Wi-Fi might be acceptable if you only use the Web UI occasionally to change the clock, it completely breaks features that rely on a stable internet connection or local network:
* **Recalbox/Batocera/Pixelcade MQTT Sync**: Will drop messages or disconnect.
* **Crypto & Stock Tickers**: API calls will timeout and fail.
* **Weather**: API calls will timeout.

**Solutions & Render Pipeline Selection:**

ArcadeMatrix RPi now features canonical `IDrawingSurface` abstraction with a configurable **Render Pipeline** selector in the Web UI (`#sys-tab-hardware`):

1. **`canvas_single` (Recommended / Default in `auto`)**: Single off-screen canvas with zero-copy row span presentation and `DirtyBounds` dirty line tracking. On static clock frames and slow-moving animations, `present()` immediately detects clean state and never touches the Broadcom memory bus or DMA engine. This completely **prevents SDIO Wi-Fi drops and buffer starvation** on Raspberry Pi!
2. **`canvas_double`**: Double-buffered off-screen canvas for maximum tear-free smoothness when Wi-Fi contention is not an issue (e.g. Ethernet / USB Wi-Fi).
3. **`direct_double`**: Direct hardware double-buffering via `rpi-rgb-led-matrix` C FFI.
4. **`direct_single`**: Direct hardware single frame-buffer.
5. **Use an Ethernet (RJ45) cable** (Pi 3B/4): Bypasses the SDIO Wi-Fi chip entirely.
6. **Use a USB Wi-Fi Dongle**: USB controllers use a different internal bus and are immune to the PWM DMA starvation.
7. **Set `disable_hardware_pulsing = true`**: Forces the matrix to use CPU bit-banging instead of hardware DMA. Your Wi-Fi will work perfectly, but you will see a slight "VHS lines" flickering effect on the matrix.

*(Note: **128x32** matrices require 4x less DMA bandwidth, so they usually run perfectly fine with hardware pulsing enabled and internal Wi-Fi active).*

*(Note on **Raspberry Pi 4**: The Pi 4 uses a much faster PCIe architecture and DMA controller. It is highly likely that it is NOT impacted by this 256x64 Wi-Fi saturation bug. However, this has not been officially tested yet as we do not have a Pi 4 on hand to confirm.)*

### Raspberry Pi Matrix Compatibility Table

| Matrix Size | Render Pipeline | Network / Pulse Configuration | Image Quality | Wi-Fi / API / MQTT |
|-------------|-----------------|-----------------------------|----------------|-------------------|
| **Any**     | **`canvas_single`** (Default) | Internal Wi-Fi + DMA Pulsing | ✅ Perfect (No flicker) | ✅ **100% Stable (Zero Drops)** |
| **128x32**  | Any Pipeline    | Internal Wi-Fi + `disable_hardware_pulsing = false` | ✅ Perfect | ✅ Stable |
| **256x64**  | `canvas_double` / `direct` | **Ethernet (RJ45)** + DMA Pulsing | ✅ Perfect | ✅ Stable |
| **256x64**  | `canvas_double` / `direct` | **USB Wi-Fi Dongle** + DMA Pulsing | ✅ Perfect | ✅ Stable |
| **256x64**  | `direct_single` | Internal Wi-Fi + `disable_hardware_pulsing = true` | ⚠️ Slight Flicker | ✅ Stable |
| **256x64**  | `direct_double` | Internal Wi-Fi + `disable_hardware_pulsing = false` | ✅ Perfect | ❌ Broken / Timeouts |

---

## 🔧 Matrix Configuration
If you have a matrix larger than 64x64 or 128x32, or if you are using a non-Adafruit HAT, you may need to tweak the `hzeller` arguments in `src/core/matrix.rs`. By default, it's set to `--led-gpio-mapping=adafruit-hat` and `128x32`.

You can also change Matrix brightness dynamically via the Web UI Settings.
- Enable Standby/Night modes.

---

## 🌟 Core Architecture Highlights (RPi Exclusives & ESP32 Alignment)

* 🎯 **Canonical Display Arbiter & Preemption Engine**: Bounded $O(1)$ zero-allocation decision pipeline with multi-source priority arbitration (`Rotation` 10 $\to$ `GIF` 20 $\to$ `Marquee` 30 $\to$ `MQTT` 40 $\to$ `InGameShowcase` 45 $\to$ `SyncCelebration` 55), `PreemptionStack<4>`, exact intent matching, and resilient orphan cleanup.
* 🧭 **Dynamic Orientation & Tate Mode (`OrientationManager`)**: Multi-angle manual and responsive rotation (0°, 90°, 180°, 270°) with automatic layout classification (`LayoutClass`) and reactive versioning.
* 🛡️ **Transparent Runtime Memory Governance (`core::memory`)**: Modeled on the ESP32 lifecycle philosophy and tailored for Raspberry Pi's 1 GB RAM — automatic `glibc` arena tuning (`M_ARENA_MAX = 2` + `malloc_trim`), shared HTTP connection pools on `EngineContext`, post-`deactivate()` retention auditing (`> 15 MB` triggers automatic `Drop` instance recycling), and a two-tier RSS watchdog (`200 MB` dormant eviction / `260 MB` active recycle) so memory stays bounded regardless of individual engine implementations.
* 🔄 **Over-The-Air (OTA) Firmware Update**: Update the single standalone Rust binary directly from the Web UI without re-flashing your SD Card image! *(Failsafe Recovery: If an OTA update ever breaks your system, plug your SD card into a PC and drop a valid firmware named `arcadematrix_recovery.bin` at the root of either the `bootfs` partition or the `DATA` partition. It will automatically install on the next boot!)*
* 🚀 **Rust Native Multi-Threaded Engine**: High-performance multi-threaded engine using Actix-web and image processing in pure compiled Rust with 0% idle CPU overhead.
* ⚡ **Zero-Copy DirtyBounds Canvas Pipeline (`canvas_single`)**: Single off-screen canvas with zero-copy row span presentation and `DirtyBounds` dirty line tracking. On static clock frames and slow-moving animations, `present()` immediately detects clean state and never touches the Broadcom memory bus or DMA engine, completely eliminating SDIO Wi-Fi drops!
* 🗂️ **Network GIF Library & Web File Manager (`/api/gifs/*`)**: Complete network management of GIF playlists directly from the Web UI! Browse playlist folders, upload animated GIFs over Wi-Fi/Ethernet, create/delete folders, rename items, and trigger automatic background library re-indexing. Native dual-orientation support (`?orientation=yoko|tate`) for both Horizontal (Yoko) and Vertical (Tate) display layouts — implemented by [@TooncesToo](https://github.com/TooncesToo)!
* 🔤 **Dynamically Loadable Fonts (`.ttf`)**: Drop any `.ttf` or `.otf` font directly into the `fonts/` folder, and the Web UI will automatically list it for use on the Clock or Date.
* 🌧️ **True Matrix Digital Rain (Katakana)**: A completely custom, buttery smooth, genuine Matrix digital rain effect (`DotGothic16`) with falling half-width Katakana and "unlit LED" negative space text punching through the rain.
