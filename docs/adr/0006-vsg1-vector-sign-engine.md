🇬🇧 English | 🇫🇷 [Français](0006-vsg1-vector-sign-engine_FR.md) | 🇪🇸 [Español](0006-vsg1-vector-sign-engine_ES.md)

# ADR-0006: Dual-Mode `VSG1` Real-Time Vector Arcade Sign Engine & Live DMD Preemption Studio

## Table of Contents

- [Status](#status)
- [Context](#context)
- [Decision](#decision)
- [Consequences](#consequences)

---

## Status
Accepted

## Context
Vintage illuminated arcade game-center and publisher signs (Sega, Nintendo, Takadanobaba Mikado, Taito, Cave, Capcom, SNK Neo-Geo, Namco, Konami, PlayStation, Xbox) combine motorized dichroic fiber-optic color wheels, gas neon tubes with starter ballast strikes, monolithic 3D extruded acrylic blocks, and rotating 4-face Akihabara rooftop cubes. Pre-rendered bitmaps or GIFs blur when scaled across HUB75 resolutions (`64×32` up to `256×64`+ YOKO and TATE) and cannot expose interactive 3D angles or real-time optical physics.

On Raspberry Pi (`ArcadeMatrix_RPI`), the engine must strictly uphold:
1. **Normative `V1.6-FinalLocked` H-Core Real-Time Parity**: `0` heap allocations (`TrackingAllocator == 0`), `0` mutexes on the `matrix-render` hot-path (`ArcSwap` atomic snapshots only), and `DirtyBounds` preservation to protect Broadcom `brcmfmac` SDIO Wi-Fi throughput.
2. **ADR-0004 Engine / Renderer Separation**: Pure state & lifecycle orchestration in `src/engines/sign.rs` (`SignEngine`) separated from pure stateless vector/optical rasterization in `src/engines/renderers/sign_vector.rs`.
3. **Dual Operating Modes**: Multi-instance rotation (`engine_id = "sign"`) AND a dedicated `🪧 Signs` WebUI studio driving the physical HUB75 LED matrix in max-priority live preemption (`DisplaySourceId::SignPreempt = 95`).

## Decision
1. **Adopt the `VSG1` Fixed-Point Binary Vector Format (`Q12.4` + IEEE 802.3 CRC-32)**:
   - Signs authored in **[ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)** (`https://red77290.github.io/arcadematrix_sign_studio/`) compile normalized SVG geometry into deterministic `VSG1` bytecode (`32-byte` header + CRC-32 + pre-triangulated `Q12.4` polygons, neon polylines, and fiber-optic emitters).
   - All `42` curated arcade & publisher signs (`65.8 KB`) are embedded in `src/engines/builtin_signs.rs`, overlaid at runtime by custom or GitHub-synced `signs/*.vsg` files on disk.

2. **Pure Zero-Allocation Vector & Light-Physics Renderer (`src/engines/renderers/sign_vector.rs`)**:
   - `VsgFrameWorkspace` pre-allocates all scanline, RGB565, and Chamfer distance-field buffers once per geometry change (`up to 512×512`), guaranteeing `0` allocations across `render_vsg_vector_frame()` (verified over 500 frames by `TrackingAllocator` in `tests/test_v16_final_locked.rs`).
   - Implements monolithic 3D solid block extrusion (`spin360`, `gimbal`), aspect-ratio-compensated wide `4:1` `cube4` (`3D Akihabara Cube`), 2-pass Chamfer gas neon glow, 37 Hz gas micro-flicker, starter ballast ignition envelope, motorized dichroic fiber-optic wheels, CPS specular sweep, and 4-neighbor SMD LED bloom.

3. **Dual-Mode Architecture (`sign` Rotation + `DisplaySourceId::SignPreempt = 95` Live Studio)**:
   - `SignEngine` registers `"sign"` in `#[distributed_slice(ENGINES)]` with `15` `ConfigField`s (`options_endpoint = Some("/api/signs")`) for multi-instance rotation playlists.
   - `SignPreemptController` publishes lock-free `ArcSwap<SignLiveSnapshot>` updates consumed by the internal `"sign_preempt"` engine instance whenever `DisplaySourceId::SignPreempt` (`priority 95`, `Persistent`, `preemptive = true`) is active in `DisplayArbiter`.
   - Nine Actix-Web endpoints (`src/api/signs.rs`) reuse `crate::core::memory::api_http_client()` for one-click GitHub `_catalog/signs.tsv` synchronization, `.vsg` upload, and zero-latency live parameter control.

## Consequences
- **100% Parity with ESP32 & Sign Studio**: Identical `VSG1` binary assets, 15-field rotation schema, REST endpoints, trilingual `EN`/`FR`/`ES` UI, and 60 FPS optical physics across ESP32, ESP32-S3, and Raspberry Pi.
- **Verified Zero-Allocation Hot-Path**: `test_vsg1_vector_sign_zero_allocation_3d_extrusion_wide_cube_and_preemption` enforces CRC-32 integrity on all 42 built-in signs, zero heap allocations on H-Core, and deterministic preemption/resume transitions.
