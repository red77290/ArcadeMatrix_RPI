🇬🇧 [English](0006-vsg1-vector-sign-engine.md) | 🇫🇷 [Français](0006-vsg1-vector-sign-engine_FR.md) | 🇪🇸 Español

# ADR-0006: Motor Vectorial en Tiempo Real de Rótulos Arcade `VSG1` Bimodo y Estudio de Preempción DMD en Vivo

## Tabla de Contenidos

- [Estado](#estado)
- [Contexto](#contexto)
- [Decisión](#decisión)
- [Consecuencias](#consecuencias)

---

## Estado
Aceptado

## Contexto
Los rótulos luminosos históricos de salones recreativos y editores de videojuegos (Sega, Nintendo, Game Center Mikado Takadanobaba, Taito, Cave, Capcom, SNK Neo-Geo, Namco, Konami, PlayStation, Xbox) combinan ruedas dicróicas motorizadas de fibra óptica, tubos de gas neón con cebador de balasto, bloques acrílicos extruidos en 3D monolítico y cubos giratorios de 4 caras de Akihabara. Los mapas de bits o GIFs prerrenderizados pierden nitidez al escalarse entre resoluciones HUB75 (`64×32` hasta `256×64`+ en YOKO y TATE) y no permiten controlar ángulos 3D ni física óptica en vivo.

En Raspberry Pi (`ArcadeMatrix_RPI`), el motor debe cumplir estrictamente:
1. **Paridad en Tiempo Real `V1.6-FinalLocked` en el hilo H-Core**: `0` asignaciones dinámicas en el heap (`TrackingAllocator == 0`), `0` mutexes en `matrix-render` (únicamente snapshots atómicos `ArcSwap`) y preservación de `DirtyBounds` para proteger el rendimiento Wi-Fi SDIO Broadcom `brcmfmac`.
2. **Separación Motor / Renderizador (ADR-0004)**: Gestión de estado aislada en `src/engines/sign.rs` (`SignEngine`) separada de la rasterización vectorial y física óptica pura en `src/engines/renderers/sign_vector.rs`.
3. **Doble Modo Operativo**: Motor de rotación multi-instancia (`engine_id = "sign"`) Y estudio dedicado `🪧 Rótulos` en la WebUI que controla directamente la matriz LED HUB75 en preempción de prioridad máxima (`DisplaySourceId::SignPreempt = 95`).

## Decisión
1. **Adoptar el Formato Vectorial Binario de Coma Fija `VSG1` (`Q12.4` + CRC-32 IEEE 802.3)**:
   - Los rótulos diseñados en **[ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)** (`https://red77290.github.io/arcadematrix_sign_studio/`) compilan geometría SVG normalizada en bytecode binario `VSG1` determinista (cabecera de `32 bytes` + `CRC-32` + polígonos pretriangulados `Q12.4`, polilíneas de neón y emisores de fibra óptica).
   - Los `42` rótulos oficiales (`65,8 KB`) se integran en `src/engines/builtin_signs.rs` y pueden ampliarse o sobrescribirse en caliente mediante archivos `signs/*.vsg` locales o sincronizados desde GitHub.

2. **Renderizador Vectorial y de Física Lumínica sin Asignaciones (`src/engines/renderers/sign_vector.rs`)**:
   - `VsgFrameWorkspace` reserva todos los búferes de scanline, RGB565 y campo de distancia Chamfer una sola vez por cambio de geometría (hasta `512×512`), garantizando `0` asignaciones dinámicas en `render_vsg_vector_frame()` (demostrado durante 500 fotogramas con `TrackingAllocator` en `tests/test_v16_final_locked.rs`).
   - Implementa extrusión 3D sólida monolítica (`spin360`, `gimbal`), cubo de 4 caras `cube4` compensado para paneles panorámicos `4:1` (`128×32`, `256×64`), halo de gas neón Chamfer de 2 pasadas, microparpadeo de 37 Hz, encendido de balasto, rueda dicróica de fibra óptica, barrido especular CPS y bloom LED SMD de 4 vecinos.

3. **Arquitectura Bimodo (`sign` en Rotación + `DisplaySourceId::SignPreempt = 95` en Vivo)**:
   - `SignEngine` registra `"sign"` en `#[distributed_slice(ENGINES)]` con `15` campos `ConfigField` (`options_endpoint = Some("/api/signs")`) para listas de rotación multi-instancia.
   - `SignPreemptController` publica actualizaciones sin bloqueo mediante `ArcSwap<SignLiveSnapshot>` consumidas a 60 FPS por la instancia interna `"sign_preempt"` cuando `DisplaySourceId::SignPreempt` (`prioridad 95`, `Persistent`, `preemptive = true`) toma el control en `DisplayArbiter`.
   - Nueve rutas Actix-Web (`src/api/signs.rs`) reutilizan `crate::core::memory::api_http_client()` para sincronizar `_catalog/signs.tsv` desde GitHub, subir archivos `.vsg` y ajustar parámetros en tiempo real.

## Consecuencias
- **Paridad del 100 % con ESP32 y Sign Studio**: Mismos archivos binarios `VSG1`, esquema de 15 parámetros en rotación, endpoints REST, interfaz trilingüe `EN`/`FR`/`ES` y física óptica a 60 FPS en Web, ESP32, ESP32-S3 y Raspberry Pi.
- **Hot-Path de Cero Asignaciones Verificado**: `test_vsg1_vector_sign_zero_allocation_3d_extrusion_wide_cube_and_preemption` valida el CRC-32 de los 42 rótulos integrados, cero asignaciones en H-Core y la transición determinista de preempción y reanudación.
