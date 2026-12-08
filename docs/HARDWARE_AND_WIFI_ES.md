# Hardware, Interferencias Wi-Fi (Líneas VHS) y Puntos Clave de Arquitectura

🇬🇧 [English](HARDWARE_AND_WIFI.md) | 🇫🇷 [Français](HARDWARE_AND_WIFI_FR.md) | 🇪🇸 Español

## Índice

- [🚀 Requisitos de hardware y Compatibilidad](#-requisitos-de-hardware-y-compatibilidad)
- [⚠️ Advertencia de Hardware: Wi-Fi & Interferencias (Líneas VHS)](#-advertencia-de-hardware-wi-fi--interferencias-líneas-vhs)
- [🔧 Configuración de la matriz](#-configuración-de-la-matriz)
- [🌟 Puntos Clave de la Arquitectura (Exclusivas de RPi y Alineación ESP32)](#-puntos-clave-de-la-arquitectura-exclusivas-de-rpi-y-alineación-esp32)

---

## 🚀 Requisitos de hardware y Compatibilidad

Gracias a la implementación nativa ultraligera en Rust (~5 MB binario, ~10 MB RAM, 0% CPU en reposo), **ArcadeMatrix ahora es totalmente compatible con hardware Raspberry Pi antiguo sin saltos de frames ni lag**:

1. **Raspberry Pi**: 
   - **Modelos Antiguos / Single-Core**: Pi 1 (B, B+, A+), Pi Zero, Pi Zero W *(¡Totalmente compatible sin lag gracias a Rust!)*
   - **Multi-Core**: Pi 2, Pi 3, Pi 4, Pi Zero 2 W *(Recomendado)*
   *(⚠️ **Advertencia para Pi 5**: la biblioteca hzeller rgb-led-matrix NO es compatible de forma nativa con Pi 5 a través de GPIO debido al nuevo chip RP1. ¡Debes usar una placa adaptadora activa para Pi 5! Se recomiendan encarecidamente Pi 4 o Zero 2W.)*
2. **Matriz LED RGB**: paneles HUB75 (p. ej. 64x64, 128x32, 256x64).
3. **Adafruit RGB Matrix HAT** (o Joy-IT, o cableado personalizado).
4. **Tarjeta MicroSD** (se recomiendan 16 GB o más para la imagen precompilada).

---

## ⚠️ Advertencia de Hardware: Wi-Fi & Interferencias (Líneas VHS)

Las Raspberry Pi (especialmente Pi 3 y Zero W) comparten el reloj del bus Wi-Fi interno con el controlador de hardware **PWM/PCM** utilizado por la matriz LED.

Al controlar matrices grandes (como **256x64**), el controlador DMA debe empujar una cantidad masiva de datos a los pines GPIO. Si el pulso de hardware está habilitado (`disable_hardware_pulsing = false`), esto crea una intensa saturación del ancho de banda DMA que **asfixia al chip Wi-Fi interno (SDIO)**, causando pérdida severa de paquetes, lag y desconexiones.

Aunque un Wi-Fi inestable puede ser aceptable si solo usas la interfaz Web ocasionalmente para cambiar el reloj, esto rompe por completo las funciones que dependen de una conexión a internet o red local estable:
* **Recalbox/Batocera/Pixelcade MQTT Sync**: perderá mensajes o se desconectará.
* **Criptomonedas y Bolsa**: las llamadas a la API fallarán por timeout.
* **Clima (Weather)**: las llamadas a la API fallarán por timeout.

**Soluciones y Selección del Pipeline de Renderizado:**

ArcadeMatrix RPi incorpora ahora la abstracción canónica `IDrawingSurface` con un selector configurable de **Pipeline de Renderizado** en la interfaz Web (`#sys-tab-hardware`):

1. **`canvas_single` (Recomendado / Por defecto en modo `auto`)**: Lienzo único fuera de pantalla con presentación por tramos de filas sin copia y seguimiento de zonas modificadas `DirtyBounds`. En fotogramas estáticos de relojes y animaciones tranquilas, `present()` detecta de inmediato el estado limpio y nunca toca innecesariamente el bus de memoria Broadcom ni el motor DMA. ¡Esto **elimina por completo las caídas de Wi-Fi SDIO y la inanición del bus** en Raspberry Pi!
2. **`canvas_double`**: Doble lienzo fuera de pantalla con intercambio de buffers para máxima fluidez sin desgarros cuando la contención Wi-Fi no es un problema (p. ej. Ethernet / Wi-Fi USB).
3. **`direct_double`**: Doble buffer de hardware directo mediante el FFI C de `rpi-rgb-led-matrix`.
4. **`direct_single`**: Framebuffer único directo de hardware.
5. **Usar un cable Ethernet (RJ45)** (Pi 3B/4): Evita el chip Wi-Fi SDIO por completo.
6. **Usar un adaptador Wi-Fi USB**: Los controladores USB usan un bus interno diferente y son inmunes a la saturación DMA del PWM.
7. **Establecer `disable_hardware_pulsing = true`**: Obliga a la matriz a usar renderizado por software (CPU bit-banging) en lugar de DMA por hardware. Tu Wi-Fi funcionará perfectamente, pero verás un ligero efecto de "líneas VHS" (parpadeo) en la matriz.

*(Nota: Las matrices **128x32** requieren 4 veces menos ancho de banda DMA, por lo que suelen funcionar perfectamente con el pulso de hardware habilitado y el Wi-Fi interno activo).*

*(Nota sobre la **Raspberry Pi 4**: La Pi 4 usa una arquitectura PCIe y un controlador DMA mucho más rápidos. Es muy probable que NO se vea afectada por este error de saturación Wi-Fi en 256x64. Sin embargo, esto aún no se ha probado oficialmente ya que no tenemos una Pi 4 a mano para confirmarlo).*

### Tabla de Compatibilidad Raspberry Pi & Resolución

| Resolución Matriz | Pipeline de Renderizado | Configuración de Red / Hardware Pulsing | Calidad de Imagen | Wi-Fi / APIs / MQTT |
|-------------|-------------------------|-----------------------------|----------------|-------------------|
| **Cualquiera** | **`canvas_single`** (Por defecto) | Wi-Fi Interno + DMA Pulsing | ✅ Perfecta (0 parpadeo) | ✅ **100% Estable (Cero Caídas)** |
| **128x32**  | Cualquier pipeline      | Wi-Fi Interno + `disable_hardware_pulsing = false` | ✅ Perfecta | ✅ Estable |
| **256x64**  | `canvas_double` / `direct` | **Cable Ethernet (RJ45)** + DMA Pulsing | ✅ Perfecta | ✅ Estable |
| **256x64**  | `canvas_double` / `direct` | **Adaptador Wi-Fi USB** + DMA Pulsing | ✅ Perfecta | ✅ Estable |
| **256x64**  | `direct_single`         | Wi-Fi Interno + `disable_hardware_pulsing = true` | ⚠️ Ligero parpadeo | ✅ Estable |
| **256x64**  | `direct_double`         | Wi-Fi Interno + `disable_hardware_pulsing = false` | ✅ Perfecta | ❌ Roto / Timeouts |

---

## 🔧 Configuración de la matriz
Si tienes una matriz más grande que 64x64 o 128x32, o si usas un HAT que no sea Adafruit, puede que necesites ajustar los argumentos de `hzeller` en `src/core/matrix.rs`. De forma predeterminada, está configurado como `--led-gpio-mapping=adafruit-hat` y `128x32`.

También puedes cambiar dinámicamente el brillo de la matriz desde los ajustes de la interfaz Web.
- Activa los modos Standby/Night.

---

## 🌟 Puntos Clave de la Arquitectura (Exclusivas de RPi y Alineación ESP32)

* 🎯 **Motor de Arbitraje y Preferencia Canónico (`DisplayArbiter`)** : pipeline de decisión acotado en $O(1)$ sin asignaciones con arbitraje de prioridades (`Rotation` 10 $\to$ `GIF` 20 $\to$ `Marquee` 30 $\to$ `MQTT` 40 $\to$ `InGameShowcase` 45 $\to$ `SyncCelebration` 55), `PreemptionStack<4>`, identidad de intención estricta y limpieza resiliente de sesiones huérfanas.
* 🧭 **Orientación Dinámica y Modo Tate (`OrientationManager`)** : soporte multiángulo manual (0°, 90°, 180°, 270°) con clasificación geométrica automática (`LayoutClass`) y versionado reactivo (`DisplayGeometry`).
* 🛡️ **Gobernanza Transparente de Memoria en Tiempo de Ejecución (`core::memory`)** : modelada según la filosofía de ciclo de vida del ESP32 y adaptada a la RAM de Raspberry Pi — ajuste automático de arenas `glibc` (`M_ARENA_MAX = 2` + `malloc_trim`), pools de clientes HTTP compartidos en `EngineContext`, auditoría de retención tras `deactivate()` (`> 15 MB` dispara reciclaje automático de instancia `Drop`) y guardián RSS de dos niveles (`200 MB` desalojo latente / `260 MB` reciclaje activo).
* 🔄 **Actualización de Firmware OTA (Over-The-Air)** : ¡Actualiza el binario nativo de Rust directamente desde la interfaz web sin tener que volver a flashear la imagen de tu tarjeta SD! *(Recuperación Failsafe: Si una actualización OTA rompe tu sistema, conecta tu tarjeta SD a un PC y suelta un firmware válido llamado `arcadematrix_recovery.bin` en la raíz de la partición `bootfs` O en la partición `DATA`. ¡Se instalará automáticamente en el próximo arranque!)*
* 🚀 **Rendimiento Nativo en Rust Multiproceso** : motor multiproceso de alto rendimiento basado en Actix-web y procesamiento gráfico en Rust puro con 0% de uso de CPU en reposo.
* ⚡ **Pipeline Canvas de Copia Cero DirtyBounds (`canvas_single`)** : lienzo único fuera de pantalla con presentación por tramos de filas sin copia y seguimiento de líneas modificadas `DirtyBounds`. ¡Elimina por completo las caídas e interferencias de Wi-Fi SDIO en chips Broadcom!
* 🗂️ **Biblioteca GIF de Red y Gestor de Archivos Web (`/api/gifs/*`)** : ¡gestión completa de playlists GIF directamente desde la Web UI! Explora carpetas de playlists, sube GIFs animados por Wi-Fi/Ethernet, crea/elimina carpetas, renombra y reindexa automáticamente en segundo plano. Soporte nativo de doble orientación (`?orientation=yoko|tate`) para visualizaciones horizontales (Yoko) y verticales (Tate) — realizado por [@TooncesToo](https://github.com/TooncesToo).
* 🔤 **Fuentes cargables dinámicamente (`.ttf`)** : deja cualquier fuente `.ttf` u `.otf` directamente en la carpeta `fonts/`, y la interfaz Web la listará automáticamente para usarla en el reloj o la fecha.
* 🌧️ **Lluvia digital Matrix real (Katakana)** : un efecto Matrix totalmente personalizado, ultra fluido y auténtico (`DotGothic16`) con Katakana de media anchura cayendo y texto en espacio negativo de «LED apagados» atravesando la lluvia.
