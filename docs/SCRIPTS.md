🇬🇧 English | 🇫🇷 [Français](SCRIPTS_FR.md) | 🇪🇸 [Español](SCRIPTS_ES.md)

# ArcadeMatrix Scripts Documentation

This document explains the purpose, prerequisites and usage of every script in
the `scripts/` directory. They help you **build**, **deploy**, **image**,
**diagnose** and **validate** ArcadeMatrix_RPi across platforms.

## Table of Contents

- [Prerequisites](#prerequisites)
- [🛠 Build](#-build)
- [🚀 Deploy](#-deploy)
- [💿 SD Image Building](#-sd-image-building)
- [🩺 Runtime / On-Pi](#-runtime--on-pi)
- [✅ Tooling & Validation](#-tooling--validation)

---

## Prerequisites

### 1. Docker
All cross-compilation and image building is handled via Docker, so you never
have to install an ARM toolchain locally.
- **macOS / Windows**: [Docker Desktop](https://www.docker.com/products/docker-desktop/) or Rancher Desktop.
- **Linux**: Docker Engine (`sudo apt install docker.io`).

### 2. SSH access to the Raspberry Pi (deploy only)
- The Pi must be reachable on your network with SSH enabled
  (`sudo raspi-config` > Interface Options > SSH).
- Note its IP address.

### 3. sshpass (Linux / macOS deploy only)
`deploy.sh` uses `sshpass` to automate password entry.
- **macOS**: `brew install hudochenkov/sshpass/sshpass`
- **Linux**: `sudo apt install sshpass`
- **Windows**: not needed — `deploy.ps1` uses native OpenSSH and prompts
  interactively (or uses key auth).

### 4. Shared defaults
`defaults.sh` centralises the credentials/paths used by the build, deploy and
image scripts (`AM_USER`, `AM_PASS`, ...). It is **sourced** by the other
scripts — edit it once instead of editing each script.

---

## 🛠 Build

### `build.sh [aarch64|armv7|all]`
Smart cross-compiler. Builds the Rust binary for 64-bit ARM (`aarch64`,
Pi 3/4/5 and Zero 2 W), 32-bit ARM (`armv7`, Pi 2/Zero) or both, inside Docker.
Defaults to `all`.
**Usage**: `bash scripts/build.sh aarch64`

The resulting binary lands in `target/<triple>/release/arcadematrix`.

---

## 🚀 Deploy

Deploy scripts auto-detect the Pi architecture, build via Docker, upload the
binary and restart the `arcadematrix` service.

### `deploy.sh` (macOS / Linux)
Flags (all optional; defaults come from `defaults.sh`):
- `--ip <IP>` — target Pi IP
- `--user <USER>` — SSH user (default `pi`)
- `--pass <PASS>` — SSH password (uses `sshpass`)
- `--skip-build` — reuse the already-compiled binary
- `--binary-path <PATH>` — deploy a specific prebuilt binary

**Usage**: `bash scripts/deploy.sh --ip 192.168.1.149 --user pi`

### `deploy.ps1` (Windows)
PowerShell equivalent using native OpenSSH. Same behaviour.
**Usage**: `./scripts/deploy.ps1 -Ip 192.168.1.149 -User pi -Pass raspberry [-SkipBuild] [-BinaryPath <path>]`

> 💡 For a running device you usually don't need to deploy at all — use the
> **OTA firmware upload** in the Web UI (System tab), which validates and swaps
> the binary over Wi-Fi. See `docs/QUICKSTART.md`.

---

## 💿 SD Image Building

### `build_image.sh`
Builds a ready-to-flash Raspberry Pi OS `.img` with ArcadeMatrix preinstalled,
via Docker. Produces a ~14 GB image sized to fit a 16 GB SD card.
**Usage**: `bash scripts/build_image.sh`

Internal helpers (not run directly):
- **`docker_builder.sh`** — runs inside the Docker container to assemble the image.
- **`chroot_setup.sh`** — runs inside the image chroot to install the OS,
  service and dependencies via `autoInstall.sh`.

---

## 🩺 Runtime / On-Pi

### `recovery.sh <PROJ_DIR>`
Runs on the Pi **before** the main service starts. Looks on the boot partition
for a recovery firmware; if present it installs it and backs it up to avoid
boot loops. Invoked automatically by the service, not by hand.

### `wifi_diag.sh`
On-Pi Wi-Fi / DMA-contention diagnostic logger. Because HW pulsing can drop
Wi-Fi/SSH, it runs detached (`setsid`), samples periodically and writes to a log
on disk you collect afterwards.
**Usage (on the Pi, as root)**: `sudo bash scripts/wifi_diag.sh`

### `run_ab_test.sh`
Automated A/B benchmark (memory-bus load vs hardware pulsing). Runs fully
detached (~6 min), survives SSH drops, and restores pulsing OFF at the end so
Wi-Fi returns. Writes `diag_*.log` files. Used for the benchmarks in
`docs/benchmarks/`.

---

## ✅ Tooling & Validation

These back the git pre-commit hook and are also runnable manually.

### `install_hooks.py`
Installs the ArcadeMatrix git hooks into `.git/hooks` (pre-commit runs the
validators + `cargo fmt --check` + tests).
**Usage**: `python3 scripts/install_hooks.py`

### `validate_docs.py`
Checks documentation drift and `config.json` key validity across the EN/FR/ES
doc set. Fails the commit if a required doc is missing or the config is invalid.

### `validate_rpi_release.py`
Validates that the release artifacts and installation scripts
(`Cargo.toml`, `autoInstall.sh`, `config.json`, the READMEs...) are present and
well-formed before a release.

### `test_companion_sync.py`
Hermetic Python 3 stdlib test suite for `tools/arcadematrix_companion_sync.py` and `tools/arcadematrix_daemon.py`. Verifies embedded `_HI2TXT_CATALOG_B85` decompression (`< 15 ms`, `>= 2,500` ROMs), `combined` / `separate` / `score_only` / scaled binary integer decoding, inter-core `±1..8 B` check-byte tolerance, M68000 byte-swapped Neo-Geo NVRAM non-regression, MAME Lua `hiscore/` + MiSTer FPGA `.nvm` / Neo-Geo `.sav` live OSD discovery, `odelot/Main_MiSTer` RetroAchievements read-only config & unlock parsing, MiSTer core taxonomy, and `MiSTer.ini` / `user-startup.sh` patching.
**Usage**: `python3 scripts/test_companion_sync.py`

### `package_tools.py`
Validates and packages all end-user PC & console companion tools from `tools/` (`tools/install.sh`, `tools/install.ps1`, `tools/rpi_emulationstation_base_os_setup.sh`, `tools/recalbox_setup_mqtt.sh`, `tools/arcadematrix_daemon.py`, `tools/arcadematrix_companion_sync.py`, `tools/mugen_extractor/`, `tools/home_assistant/`, and `tools/README*.md`) into `ArcadeMatrix-tools.zip` for GitHub Releases, normalizing `.sh`/`.py` line endings to LF with `0755` permissions and excluding Python caches.
**Usage**: `python3 scripts/package_tools.py [--verify-only] [--output ArcadeMatrix-tools.zip]`

### `test_tools_e2e.py`
Hermetic End-to-End (E2E) validation suite for `ArcadeMatrix-tools.zip`. Builds and unzips the standalone archive in an isolated directory, checks `0755` permissions + LF line endings + `sh -n` / `bash -n` syntax, starts local HTTP (`/api/mqtt/broker-target`) and raw TCP MQTT v3.1.1 servers, and validates `tools/install.sh` + `tools/install.ps1` (via `pwsh` when installed) across mocked Batocera, Recalbox, RetroPie, and MiSTer FPGA SSH consoles (byte-exact 150 KB `arcadematrix_companion_sync.py` transfer, `MiSTer.ini` / `user-startup.sh` patching, live OSD `.mra`/`.mgl`/SAM browsing, live `sync_meta` / `celebrate` `.hi` & `.nvm` high-score MQTT events, and live double-forked daemon + watchdog startup), plus `tools/mugen_extractor/mugen_extractor.py`.
**Usage**: `python3 scripts/test_tools_e2e.py`
