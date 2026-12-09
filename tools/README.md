# tools/

🇬🇧 English | 🇫🇷 [Français](README_FR.md) | 🇪🇸 [Español](README_ES.md)

PC/manual-side utilities for ArcadeMatrix_RPi. These are standalone companion tools (not compiled into the Rust daemon) that you run separately on your computer or on your retro console (Recalbox / Batocera / RetroPie / MiSTer FPGA).

## Table of Contents

- [`mugen_extractor/`](#mugen_extractor)
- [`rpi_emulationstation_base_os_setup.sh` (and `recalbox_setup_mqtt.sh`)](#rpi_emulationstation_base_os_setupsh-and-recalbox_setup_mqttsh)

---

## `mugen_extractor/`

Converts MUGEN fighting-game character files (`.sff`/`.air`) into the `.fgt` binary sprite format
used by both this project's `src/engines/fighter.rs` **and** the ESP32 sibling project's
`FighterEngine` (C++) - it's the same tool, kept identical in both repos since there's no shared
package mechanism between the two independent codebases. See `mugen_extractor/README.md` for full
usage.

## `rpi_emulationstation_base_os_setup.sh` (and `recalbox_setup_mqtt.sh`)

A standalone shell script you copy onto your retro gaming console (Recalbox, Batocera, RetroPie, or MiSTer FPGA) and run **directly on the device over SSH**
(not from your PC) to install the "now playing" MQTT daemon:

1. `ssh <user>@<console-ip>` (e.g., `root@<ip>` with password `recalboxroot` for Recalbox, `root`/`linux` for Batocera, `pi`/`raspberry` for RetroPie, `root`/`1` for MiSTer FPGA).
2. Run the script:
   ```bash
   sh /tmp/rpi_emulationstation_base_os_setup.sh
   ```
3. Enter your ArcadeMatrix device's IP (ESP32 or Raspberry Pi) when prompted.
4. Select your target system:
   - `1: Auto-Detect`
   - `2: Recalbox`
   - `3: Batocera`
   - `4: RetroPie`
   - `5: MiSTer FPGA`
5. The script automatically installs the daemon, hooks into the OS lifecycle (EmulationStation scripts, services, runcommand hooks, or `/media/fat/MiSTer.ini` + `/media/fat/linux/user-startup.sh`), and starts it live immediately.

What it installs:
- A small Python daemon (`arcadematrix_daemon.py` or EmulationStation event hook) that monitors game selection, launch, and exit events (including MiSTer FPGA `/tmp/*` OSD `.mra`/`.mgl`/core events via Linux `inotify` + O(1) RAM directory cache) and publishes `{"status": "playing"|"browsing"|"stopped", "game": "<rom basename>", "system": "<SystemId>", "title": "<display title>"}` over persistent QoS 1 MQTT on `system/playing/<os>` (`system/playing/recalbox`, `system/playing/batocera`, `system/playing/retropie`, or `system/playing/mister`):
  - `"title"` is optional and automatically included when the human-readable console title (Recalbox `Game=` in `/tmp/es_state.inf`, Batocera `$5`, or MiSTer `.mra` `<name>`) differs from `"game"`, allowing `dmd_media_showcase` to resolve arcade/console ROM shortnames via `fallback_query`.
  - Publishing `"browsing"` or `"stopped"` upon exiting a game restores menu marquees in `0 ms` and triggers `FrontendSync` to abort any in-flight Showcase conversion worker processes on the server (`DELETE /api/v1/clients/{sync_id}/queue`, with `0` HTTP `DELETE` traffic during normal menu browsing).
- `arcadematrix_companion_sync.py`: single-file Python 3 stdlib companion sync helper (Recalbox / Batocera / RetroPie / MiSTer FPGA) that extracts local MAME/FBNeo `.hi`, MiSTer `/media/fat/config/nvram/*.nvm` & Neo-Geo `/media/fat/saves/NEOGEO/*.sav`, and NVRAM high scores using an embedded `hi2txt-xml` catalog (~3,020 ROMs, exact + `±1..8 B` inter-core tolerant passes + live OSD `st_mtime` watcher), plus RetroAchievements progress & live `[RCHEEVOS]` / `odelot/Main_MiSTer` trophy celebrations.
- Startup integration keeping the daemon active across reboots.

**Note for users who also have an ESP32 ArcadeMatrix device**:
This daemon and topic standard (`system/playing/#`) are 100% identical and compatible across both ESP32 and Raspberry Pi versions. A single installation on your console serves both devices simultaneously. You can also run the PC-side automated installer (`tools/install.sh` / `tools/install.ps1`).

**Normally this happens automatically via the web UI's SSH install feature** (`src/core/ssh_installer.rs`,
triggered from the Settings page) - this script is the manual fallback for when you'd rather not
give the app your Recalbox's SSH credentials, or need to inspect/customize exactly what gets
installed before running it.
