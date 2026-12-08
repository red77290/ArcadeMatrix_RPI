🇬🇧 [English](CONFIGURATION.md) | 🇫🇷 [Français](CONFIGURATION_FR.md) | 🇪🇸 Español

# Configuración Detallada (config.json) - Raspberry Pi

El sistema de configuración se basa exclusivamente en un único archivo `config.json` ubicado en la raíz del proyecto (o en la partición **DATA** de la imagen precompilada). Gestiona el controlador de hardware, la red, la integración MQTT, el comportamiento del sistema, la seguridad de la API y la lógica desacoplada de cada motor ("instancias").

> El formato heredado `conf.ini` se ha eliminado por completo. `config.json` es ahora la **única fuente de verdad**. En el arranque, el archivo se valida y se autorrepara (ver §8), así que un archivo parcial o editado a mano es seguro: las claves que falten se vuelven a crear con sus valores por defecto.

---

## Índice

- [1. Estructura Global](#1-estructura-global)
- [2. El Bloque `"matrix"` (Controlador Hardware)](#2-el-bloque-matrix-controlador-hardware)
- [3. El Bloque `"wifi"`](#3-el-bloque-wifi)
- [4. El Bloque `"system"` (Entorno y Espera)](#4-el-bloque-system-entorno-y-espera)
- [5. El Bloque `"mqtt"` (Marquees Recalbox / Batocera / RetroPie y Showcase en Juego)](#5-el-bloque-mqtt-marquees-recalbox--batocera--retropie-y-showcase-en-juego)
- [5b. El Bloque `"data_mqtt"` (broker MQTT Data)](#5b-el-bloque-data_mqtt-broker-mqtt-data)
- [6. Seguridad de la API (`api_auth_enabled` / `api_token`)](#6-seguridad-de-la-api-api_auth_enabled--api_token)
- [7. Motores: `"instances"` & `"rotation"`](#7-motores-instances--rotation)
- [8. Validación Autorreparable](#8-validación-autorreparable)
- [9. Configuraciones de Motores](#9-configuraciones-de-motores)

---

## 1. Estructura Global

```json
{
  "matrix": { ... },
  "wifi": { ... },
  "mqtt": { ... },
  "data_mqtt": { ... },
  "showcase": { ... },
  "system": { ... },
  "instances": [ ... ],
  "rotation": [ ... ],
  "api_auth_enabled": false,
  "api_token": ""
}
```

---

## 2. El Bloque `"matrix"` (Controlador Hardware)

Este bloque configura los parámetros DMA para la biblioteca hzeller `rpi-rgb-led-matrix`. Cambiar cualquier valor de hardware activa un reinicio automático para que la nueva configuración del controlador tenga efecto.

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `width` | `int` | Ancho de un solo panel (ej. `64`). |
| `height` | `int` | Alto de un solo panel (ej. `32`). |
| `chain_length` | `int` | Número de paneles encadenados horizontalmente. |
| `parallel` | `int` | Número de cadenas de paneles en paralelo (`1`–`3`, por defecto `1`). |
| `power_limit_percent` | `int` | Límite global de potencia / brillo de la matriz en porcentaje (`1`–`100`, por defecto `40`). |
| `force_single_buffer` | `bool` | Fuerza el modo de buffer único cuando es `true` (por defecto `false`). |
| `color_depth` | `int` | Profundidad de color lógica en bits (`24` por defecto). |
| `mapping` | `String` | Cableado/mapeo GPIO (`regular`, `adafruit-hat`, `adafruit-hat-pwm`, ...). |
| `pixel_mapper` | `String` | Cadena opcional de pixel-mapper hzeller (`""` por defecto, `"U-mapper"`, `"V-mapper"`, `"U-mapper;Rotate:180"`, ...). Pliega largas cadenas HUB75 horizontales en superficies físicas multifila (ej. `8` paneles `64×32` con `"U-mapper"` y `parallel: 3` → `256×192`). |
| `ui_scale` | `String` | Escalado entero Nearest-Neighbor de la interfaz para grandes muros LED multipanel (`"auto"` por defecto, `"1"`, `"2"`, `"3"`, `"4"`). En modo `"auto"`, permanece **estrictamente en `1x`** en todas las resoluciones estándar y TATE (`64×32`, `32×64`, `64×64`, `128×32`, `32×128`, `128×64`, `64×128`, `256×64`, `64×256`) y solo activa `2x`/`3x`/`4x` cuando `min(width, height) >= 128` y `max(width, height) >= 192` (ej. `256×192` → `2x` `128×96`, `512×384` → `4x` `128×96`). El reproductor `gifs` y los flujos de vídeo/panoramas de `DMD Media Showcase` mantienen el renderizado nativo `1x` a pantalla completa mientras que la Tarjeta de Intro Fase 1 aprovecha el escalado. |
| `driver_chip` | `String` | Chip controlador (`SHIFTREG`, `FM6126A`). |
| `rgb_sequence` | `String` | Orden de colores (`RGB`, `RBG`, `BGR`, ...). Corrige aquí colores intercambiados. |
| `clk_phase` | `bool` | Inversión de fase de reloj (`false` por defecto). |
| `latch_blanking` | `int` | Ciclos de latch blanking (`0`–`8`, por defecto `1`). |
| `matrix_power` | `bool` | Estado de encendido por software de la matriz LED (`true` por defecto). |
| `slowdown` | `int` | Ralentización GPIO (`1`–`4`). Auméntala en Pi 3/4 si ves artefactos. |
| `pwm_bits` | `int` | Profundidad de color. Valor por defecto `11`; bájalo a `8` para ahorrar CPU. |
| `pwm_lsb_nanoseconds` | `int` | Ajuste del ancho de pulso LSB (avanzado, por defecto `130`). |
| `disable_hardware_pulsing` | `bool` | Ponlo en `true` para evitar que DMA asfixie el Wi-Fi interno (ligero parpadeo). |
| `limit_refresh_rate_hz` | `int` | Limita la frecuencia de refresco (`0` = sin límite). |
| `row_address_mode` | `int` | Tipo de direccionamiento de filas para paneles exóticos (`0` por defecto). |
| `multiplexing` | `int` | Tipo de multiplexado del panel (`0` por defecto). |
| `panel_type` | `String` | Cadena opcional de inicialización del panel (ej. `FM6126A`), normalmente vacía. |
| `rotation` | `int` | Orientación física de la pantalla en grados (`0`, `90`, `180`, `270`, por defecto `0`). |
| `transition_effect` | `String` | Efecto de transición visual aplicado al cambiar la orientación (`none`, `vortex`, `fade`, `slide`, ...). Por defecto `none`. |
| `transition_duration_ms` | `int` | Duración de la transición de orientación en milisegundos (`100`–`3000`, por defecto `500`). |
| `render_pipeline` | `String` | Pipeline de renderizado de hardware y estrategia de buffer: `auto` (selección automática por defecto), `canvas_single` (**Recomendado**, lienzo único fuera de pantalla con seguimiento de zonas modificadas 'dirty bounds' que protege el bus SDIO Wi-Fi de la saturación), `canvas_double` (doble buffer con lienzo), `direct_double` (doble buffer directo sin copia vía controlador C), `direct_single` (buffer directo simple). Por defecto `canvas_single`. |
| `slot_transition` | `String` | Efecto reproducido cuando la rotación pasa a la siguiente pantalla (`wipe`, `curtain`, `shutter`, `dissolve`, `checker`, `matrix`, `slide`, `zoom`, `glitch`, `random`, `none`). Por defecto `none`. |
| `slot_transition_duration_ms` | `int` | Duración de la transición entre pantallas, en milisegundos (`100`-`3000`, por defecto `500`). |

> El brillo diurno en vivo **no** se almacena en este bloque; se controla en tiempo de ejecución desde la interfaz Web (deslizador del Dashboard → `POST /api/system { "brightness_limit": 0-100 }`). El brillo nocturno vive en el bloque `system` (§4).

---

## 3. El Bloque `"wifi"`

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `ssid` | `String` | El nombre de su red Wi-Fi. |
| `password` | `String` | La clave WPA2. |
| `hostname` | `String` | Nombre de host del dispositivo anunciado en la red. |
| `configured` | `bool` | Ponlo en `false` para forzar un intento de (re)conexión en el próximo arranque. Se vuelve a poner en `true` automáticamente al tener éxito. |
| `disable_internal` | `bool` | Si usa un adaptador USB externo, deshabilita el Wi-Fi interno de la Pi (cambiar esto activa un reinicio). |

También puedes enviar credenciales en tiempo de ejecución con `POST /api/wifi { "ssid": "...", "password": "..." }`, lo que establece `configured=false` y reinicia el aprovisionamiento de red.

---

## 4. El Bloque `"system"` (Entorno y Espera)

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `timezone` | `String` | Cadena POSIX (ej. `CET-1CEST,M3.5.0,M10.5.0/3`). |
| `format_24h` | `bool` | Formato de hora. `true` = 23:00, `false` = 11:00 PM. |
| `lang` | `String` | Idioma del sistema (ej. `en`, `fr`, `es`). |
| `temp_unit` | `String` | Unidad global de temperatura (`"C"` para Celsius o `"F"` para Fahrenheit, por defecto `"C"`). |
| `night_mode_enabled` | `bool` | Activa el apagado automático / la reducción de brillo por la noche. |
| `turn_off_at` | `String` | Hora de inicio de espera (ej. `"23:00"`). |
| `wake_up_at` | `String` | Hora de despertar (ej. `"07:00"`). |
| `night_brightness` | `int` | Brillo de espera (`0` = matriz completamente apagada). |
| `day_brightness` | `int` | Brillo diurno en vivo (`0`–`100`). Se ajusta con el control del panel y se conserva tras un reinicio. |
| `idle_fighter_enabled` | `bool` | Interruptor principal de la superposición decorativa de Luchador sobre las pantallas de rotación inactivas (activación por pantalla mediante cada entrada de rotación). |
| `idle_fighter_interval` | `int` | Segundos entre dos animaciones de combate (mínimo `1`, por defecto `10`). |
| `idle_fighter_speed` | `int` | Porcentaje de velocidad de animación para el overlay de Luchador (`25`–`200`, por defecto `100`). |
| `install_id` | `String` | UUID v4 RFC 4122 anónimo generado automáticamente en el primer arranque (`xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`) para el conteo deduplicado de la flota OTA. |
| `ota_auto_check` | `bool` | Comprueba automáticamente nuevas versiones al abrir la WebUI (máx. 1 vez cada 12h, por defecto `true`). |

---

## 5. El Bloque `"mqtt"` (Marquees Recalbox / Batocera / RetroPie y Showcase en Juego)

| Clave | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `enabled` | `bool` | `false` | Activa el listener MQTT (`FrontendSync`) para marquees estilo Pixelcade y eventos de consola. |
| `broker` | `String` | `"127.0.0.1"` | IP/host del broker MQTT local o de respaldo (`127.0.0.1` utiliza el broker Mosquitto local de la Raspberry Pi en modo autónomo). |
| `port` | `int` | `1883` | Puerto del broker. |
| `user` | `String` | `""` | Usuario del broker (opcional). |
| `pass` | `String` | `""` | Contraseña del broker (opcional). |
| `device_name` | `String` | `"arcadematrix"` | Identificador publicado por este dispositivo. |
| `allow_overlay` | `bool` | `false` | Permite overlays decorativos (ej. Street Fighter) sobre las pantallas MQTT/marquee. |
| `use_showcase_broker` | `bool` | `true` | Cuando `showcase.enabled` es `true` y Showcase está accesible, comparte automáticamente el broker MQTT de Showcase y detiene el servicio `mosquitto.service` local para liberar RAM (reiniciándolo automáticamente si Showcase se apaga). |
| `ingame_showcase_enabled` | `bool` | `true` | Al lanzar un juego (`playing`) con Showcase activo, muestra al instante la marquesina local (`0 ms`), solicita la Ficha Informativa + Panoramas + Vídeo Gameplay en la ranura aislada `{dmd_id}_sync` (`rpi_<serial>_games_<WxH>_sync`) enviando el nombre de ROM (`game`) y el título de consola (`title` -> `fallback_query`, límite de `120s`), realiza la transición suavemente cuando está lista y aborta automáticamente cualquier proceso de conversión en el servidor (`DELETE /api/v1/clients/{sync_id}/queue`) al salir del juego. La detección local prioriza automáticamente `.dmdz` sin pérdida frente a `.gif` en `showcase[_tate]/<system>/`. |
| `ingame_save_to_sd` | `bool` | `false` | Guarda automáticamente en el almacenamiento local las secuencias completas de Showcase en juego como `showcase[_tate]/<system>/<rom>.dmdz` (`DMDZ` v2 True-RGB565 de 16 bits sin pérdida con metadatos `DMDM` integrados, renombrado atómico `.tmp` y eliminación de cualquier `.gif` anterior equivalente) para reproducirlas localmente con `0` llamadas de red en futuros inicios. |
| `ingame_override_existing` | `bool` | `false` | Reemplazo inteligente por metadatos: cuando ya existe un archivo `showcase[_tate]/<system>/<rom>.dmdz` (o `.gif`) localmente y Showcase está accesible, extrae su firma `16-hex` (`sig`) integrada y envía `if_none_match_sig` a Showcase. Reproduce el archivo local al instante en `"not_modified"` (`0` transcodificación) o si Showcase está desconectado; regenera y reemplaza atómicamente el archivo solo cuando cambiaron los ajustes de Tarjeta, Vídeo, FPS, idioma, resolución o perfil de Studio. |
| `ingame_cycle_mode` | `String` | `"alternating"` | Ciclo durante la partida: `"alternating"` (alterna Showcase y pausa en marquesina), `"once"` (reproduce Showcase una vez y mantiene la marquesina) o `"loop"` (repite Showcase continuamente). |
| `ingame_marquee_interval_sec` | `int` | `45` | Segundos que permanece visible la marquesina fija entre ciclos Showcase cuando `ingame_cycle_mode` es `"alternating"` (`5`–`600`). |
| `card_style_source` | `String` | `"showcase_profile"` | `"showcase_profile"` hereda el perfil visual configurado en Showcase Studio; `"custom"` aplica las opciones personalizadas de Tarjeta y Vídeo de abajo directamente desde el DMD. |
| `include_card_intro` | `bool` | `true` | (Modo `custom`) Incluye la introducción de Ficha Informativa animada antes de panoramas y vídeo. |
| `card_layout` | `String` | `"classic_split"` | (Modo `custom`) Diseño de tarjeta: `"classic_split"`, `"badge_header"`, `"full_art"` o `"minimal"`. |
| `card_theme` | `String` | `"tinted"` | (Modo `custom`) Tema visual de tarjeta: `"tinted"`, `"neon_border"` o `"poster_wash"`. |
| `include_poster` | `bool` | `true` | (Modo `custom`) Muestra la minicarátula en la Ficha Informativa. |
| `include_synopsis` | `bool` | `true` | (Modo `custom`) Desplaza la sinopsis localizada del juego en la Ficha Informativa. |
| `text_scroll_speed` | `String` | `"normal"` | (Modo `custom`) Velocidad de desplazamiento de la sinopsis (`"slow"`, `"normal"`, `"fast"` o `"1"` a `"10"`). |
| `jacket_panorama` | `bool` | `true` | (Modo `custom`) Panorama vertical de la carátula completa tras la Ficha Informativa. |
| `marquee_panorama` | `bool` | `false` | (Modo `custom`) Panorama vertical del banner marquee arcade. |
| `snapshot_panorama_count` | `int` | `0` | (Modo `custom`) Número de capturas de pantalla en panorama (`0`–`5`). |
| `include_video` | `bool` | `true` | (Modo `custom`) Transmite el clip de vídeo de gameplay tras la ficha y los panoramas. |
| `video_max_duration_s` | `int` | `12` | (Modo `custom`) Duración máxima del vídeo de gameplay en segundos (`2`–`120`). |
| `video_fps` | `int` | `15` | (Modo `custom`) Cuadros por segundo objetivo del vídeo (`8`–`60`). |
| `video_mode` | `String` | `"auto_action"` | (Modo `custom`) Modo de encuadre de vídeo: `"auto_action"`, `"panorama"` o `"center_crop"`. |
| `color_boost` | `String` | `"auto"` | (Modo `custom`) Perfil de color LED HUB75: `"auto"`, `"pixel_art"`, `"anime"` o `"cinema"`. |
| `sync_show_hiscores` | `bool` | `true` | Muestra de forma oportunista la tarjeta `HallOfFameCard` (Top 5 de récords arcade) durante `playing` cuando existen puntuaciones `.hi` / `hi2txt` para el juego. |
| `sync_show_ra` | `bool` | `true` | Muestra de forma oportunista la tarjeta `RetroAchievementsCard` (barra de XP RPG, puntos, borde dorado hardcore, última insignia) durante `playing` cuando existen datos de RA. |
| `sync_celebrate_events` | `bool` | `true` | Activa la celebración a 60 FPS de 7,5s (`SyncCelebration`, Prioridad 55) con fuegos artificiales Q8.8 y cameos de héroes al desbloquear un logro de RetroAchievements o batir un récord Top 3 arcade. |
| `sync_card_duration_sec` | `int` | `8` | Duración en pantalla en segundos (`5`–`20`) de las tarjetas `HallOfFameCard` y `RetroAchievementsCard` en el ciclo en juego. |
| `ra_web_api_key` | `String` | `""` | Clave Web API de RetroAchievements opcional compartida con el script complementario de la consola vía `GET /api/mqtt/broker-target`. |
| *(auto-suscripción)* | `system/playing/#` | — | Se suscribe automáticamente a todos los sistemas retro compatibles: `system/playing/recalbox`, `system/playing/batocera`, `system/playing/retropie`. |

### Descubrimiento Dinámico del Broker, Aislamiento `{dmd_id}_sync`, Aborto de Conversiones y Vaciado de Caché
- **Instalación en Consola en 1 Clic (`POST /api/mqtt/install`)**: Instala el daemon de sincronización en Recalbox, Batocera o RetroPie por SSH directamente desde la interfaz Web (guardando únicamente `DMD_HOST`), reenviando automáticamente tanto el nombre base de la ROM (`game`) como el título legible de la consola (`title` -> `fallback_query` en Showcase cuando difiere), y obtiene sus logs en vivo mediante `POST /api/mqtt/logs`.
- **Cero Reinstalación de Scripts (`GET /api/mqtt/broker-target`)**: Los scripts de consola consultan dinámicamente `GET /api/mqtt/broker-target` (con respaldo automático a `<DMD_HOST>:1883`), por lo que encender o apagar Showcase nunca requiere reinstalar los scripts en la consola.
- **Ranura Dedicada `{dmd_id}_sync` y Aborto Determinista de Conversiones (`DELETE /api/v1/clients/{sync_id}/queue`)**: Las solicitudes en partida se ejecutan en una ranura efímera de cliente `rpi_<serial>_games_<WxH>_sync` (`mark_seen: false`, tiempo máximo de preparación de `120s`) para no alterar nunca las colas autónomas `N+1` de rotación de Showcase. Controlado localmente mediante la guarda `remote_sync_dirty` (`0` peticiones HTTP al navegar por los menús), salir de un juego (`browsing`/`stopped`), iniciar otro juego, alcanzar el timeout de `120s` o completar un ciclo `"once"` dispara un único `DELETE /api/v1/clients/{sync_id}/queue` asíncrono que cancela la cola y termina de inmediato todos los `1..N` árboles de procesos workers activos (`dmd_show_converter`, `ffmpeg`, `yt-dlp`) asociados a `{sync_id}` en el servidor.
- **Vaciado de Caché en 1 Clic (`POST /api/showcase/cache/evict`)**: En **Sistema → MQTT & API → 🎮 FrontendSync** (y **🎬 DMD Media Showcase**), el botón **🗑️ Vaciar Caché de Showcase** limpia al instante la caché persistente de conversiones On-Demand de Showcase cuando cambias el estilo de las tarjetas.

> [!NOTE]
> Para Batocera, se requiere la versión **v33 o superior** para el cambio dinámico de marquesinas durante la navegación (hooks `game-selected` y `system-selected`). Batocera v32 y versiones anteriores solo activan eventos de inicio/parada de juego. Recalbox es compatible en todas sus versiones.

---

## 5b. El Bloque `"data_mqtt"` (broker MQTT Data)

Credenciales del broker para el motor `mqttdata`. Esta conexión es distinta del bloque `"mqtt"` de arriba (marquesinas / control, que puede tomar la pantalla). Nada corre en segundo plano: el motor solo se conecta mientras su pantalla está activa y se desconecta al salir de la rotación.

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `broker` | `String` | Host o IP del broker. |
| `port` | `int` | Puerto del broker (por defecto `1883`). |
| `user` | `String` | Usuario (opcional). |
| `pass` | `String` | Contraseña (opcional). |

El id de cliente MQTT es `<hostname>-data`. Los cambios se aplican en la siguiente activación del motor (sin reinicio).

## 6. Seguridad de la API (`api_auth_enabled` / `api_token`)

Estas dos claves de nivel superior protegen los endpoints de escritura/administración.

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `api_auth_enabled` | `bool` | Si es `true`, los endpoints sensibles requieren que la cabecera `X-API-Token` coincida con `api_token`. |
| `api_token` | `String` | Token secreto (generado automáticamente en el primer arranque). La interfaz Web lo envía como `X-API-Token`. |

Está desactivado por defecto para que la interfaz Web incluida funcione inmediatamente. Actívalo si el dispositivo es accesible más allá de una LAN de confianza.

---

### Opciones de una instancia de reloj

Además de `theme`, `font`, `size` y los colores, una instancia de reloj admite:

| Clave | Tipo | Descripción |
| :--- | :--- | :--- |
| `clock_glow` | `enum` | Contorno alrededor de los dígitos: `0` ninguno, `1` neón (el color elegido a plena intensidad con un centro casi blanco, como lo dibuja la cara Matrix), `2` un color propio. Por defecto `0`. |
| `clock_glow_color` | `color` | Color del contorno cuando `clock_glow` es `2` (por defecto `#00FF41`). |

Los temas `30` a `34` y `37` son caras adaptadas de los clockfaces de Clockwise. Las marcadas
`(256x64)` están diseñadas para un panel ancho y muestran un aviso en los pequeños.

---

## 7. Motores: `"instances"` & `"rotation"`

La arquitectura desacoplada permite crear múltiples copias independientes y configuradas de forma distinta del mismo Motor.

### `"instances"`
Un array que contiene la configuración de cada bloque lógico.

```json
{
  "instance_id": "crypto_main",
  "engine_id": "crypto",
  "config": {
    "symbols": "BTC,ETH,SOL"
  }
}
```
* `instance_id`: Nombre único de este bloque.
* `engine_id`: El identificador interno del Motor Rust (debe ser un motor registrado — ver §9).
* `config`: Un mapa plano de valores `String` específicos del motor, validado contra su `ConfigSchema`.

Editar una instancia a través de la interfaz Web (`POST /api/instances`) se aplica **en vivo, sin reinicio**: el runtime llama al `on_config_changed()` del motor en el siguiente frame (hot-reload Lazy-Once). Añadir o eliminar una instancia reinicia limpiamente la rotación.

### `"rotation"`
Define el orden de visualización, la duración por slot y la activación de overlays transversales.

```json
{
  "instance_id": "crypto_main",
  "duration_sec": 30,
  "overlays": {
    "fighter": true
  }
}
```
* `instance_id`: Nombre de la instancia objetivo.
* `duration_sec`: Duración en pantalla en segundos (o cuota de reproducción para motores autónomos como GIF).
* `overlays.fighter`: (`bool`) Interruptor granular para el overlay decorativo de lucha M.U.G.E.N en esta pantalla específica.

Solo se inicializan las instancias enumeradas aquí, ahorrando memoria para funciones no utilizadas. La rotación se puede editar desde el panel **Rotation** de la interfaz Web (`GET`/`POST /api/rotation`).

> **Persistencia Legible**: Al guardarse en disco (`config.json`), el archivo siempre se escribe formateado con sangrías claras para permitir su inspección y modificación manual segura.

---

## 8. Validación Autorreparable

En cada arranque **y** en cada escritura vía `POST /api/instances`, el `ConfigSanitizer` reconcilia cada instancia con el `ConfigSchema` de su motor:

* **Clave faltante** → se inyecta el `default_value` del schema.
* **Integer / Float** → se parsea y, si está fuera de `min`/`max`, se limita o se restablece al valor por defecto (según el `validation_policy` del campo).
* **Boolean** → se normaliza (`true/1/yes/on` → `true`, `false/0/no/off` → `false`); un valor no parseable vuelve al valor por defecto.
* **Options** → el valor debe ser uno de los options declarados (lista separada por comas para selección múltiple); de lo contrario vuelve al valor por defecto.
* **Claves obsoletas** → las claves que ya no están presentes en el schema (por ejemplo después de una OTA que renombró un campo) se eliminan.

El resultado se guarda de forma atómica, por lo que una OTA que añade un nuevo campo lo autorrellena sin ninguna intervención del usuario.

---

## 9. Configuraciones de Motores

Cada motor anuncia sus propios campos mediante su `ConfigSchema` (descubrible en `GET /api/engines`, que es lo que alimenta la interfaz Web dinámica). Los motores más comunes:

### Motor: `clock`
| Campo | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `theme` | `Options` | `0` | Índice del tema de reloj animado: `0` = Digital Estándar, `1` = Flip Clock, `2` = Cyberpunk, `3` = Word Clock, `4` = Binary Clock, `5` = Pac-Man, `6` = Tetris, `7` = Slot Machine, `8` = Versus (M.U.G.E.N), `9` = Pong, `10` = Matrix Rain (Katakana), `30` = Mario (patada al caparazón Koopa y escalada vertical Tate), `31` = Castlevania (Simon Belmont y latigazo), `32` = Pocket Index (Pokémon), `33` = World Clock, `34` = Ms. Pac-Man, `35` = Mega Man (disparo Buster cargado y Metool), `37` = Words Clock, `39` = Sonic (Green Hill y Badnik Motobug), `41` = Metal Slug (Marco Rossi, tanque Di-Cokka y granadas). |
| `format` | `String` | `%H:%M:%S` | Formato de hora strftime. |
| `font` | `String` | `PressStart2P.ttf` | Archivo de fuente de `/fonts/`. |
| `timezone` | `Options` | `Europe/Paris` | Zona horaria o región. |
| `size` | `int` | `2` | Factor de escalado de la fuente. |
| `clock_speed` | `int` | `100` | Velocidad de animación en porcentaje (caída de Tetris, barrido de Pac-Man, carrera de Mario); menor es más lento. |
| `clock_glow` | `Options` | `0` | Halo alrededor de los dígitos (`0` desactivado, `1` neón, `2` color de contorno propio). |
| `clock_glow_color` | `String` | `#00FF41` | Color del contorno cuando `clock_glow` es `2`. |
| `color_1` | `String` | `#FFFFFF` | Color hexadecimal primario (inicio de degradado en tema Custom). |
| `color_2` | `String` | `#FFFFFF` | Color hexadecimal secundario (fin de degradado en tema Custom). |
| `offset_x` | `int` | `0` | Desplazamiento horizontal en píxeles. |
| `offset_y` | `int` | `0` | Desplazamiento vertical en píxeles. |

### Motor: `date`
| Campo | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `theme` | `Options` | `0` | Índice del tema de fecha. |
| `format` | `String` | `%d/%m` | Formato de fecha strftime. |
| `font` | `String` | `PressStart2P.ttf` | Archivo de fuente de `/fonts/`. |
| `timezone` | `Options` | `Europe/Paris` | Zona horaria o región. |
| `size` | `int` | `2` | Factor de escalado de la fuente. |
| `color_1` | `String` | `#FFFFFF` | Color hexadecimal primario. |
| `color_2` | `String` | `#FFFFFF` | Color hexadecimal secundario. |
| `offset_x` | `int` | `0` | Desplazamiento horizontal en píxeles. |
| `offset_y` | `int` | `0` | Desplazamiento vertical en píxeles. |

### Motor: `dashboard` (Smart Dashboard Hub)
| Campo | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `theme` | `Options` | `0` | `0` (Cyberpunk Neon), `1` (Amber HUD), `2` (Minimalist Luxury), `3` (Matrix Phosphor) | Paleta de colores para widgets y bordes del dashboard. |
| `clock_mode` | `Options` | `1` | `0` (Digital), `1` (Esfera), `2` (Mínimo) | Estilo de visualización del reloj. |
| `timezone` | `Options` | `system` | `system` o zona IANA | Zona horaria o ajuste del sistema del dispositivo. |
| `format_24h` | `Options` | `system` | `system`, `true`, `false` | Formato de hora de 24h o 12h. |
| `temp_unit` | `Options` | `system` | `system`, `C`, `F` | Celsius (°C) o Fahrenheit (°F). |
| `lang` | `Options` | `system` | `system`, `en`, `fr`, `es` | Idioma para textos y fechas del dashboard. |
| `show_clock` | `bool` | `true` | `true`, `false` | Muestra el reloj principal. |
| `show_world_clock` | `bool` | `true` | `true`, `false` | Muestra zonas horarias mundiales secundarias (`NYC`, `TYO`, `LON`...). |
| `world_clocks` | `String` | `NYC,TYO,LON` | Códigos de ciudad | Zonas horarias separadas por comas (ej. `NYC,TYO,LON,PAR`). |
| `show_weather` | `bool` | `true` | `true`, `false` | Muestra el pronóstico del clima y temperatura exterior. |
| `weather_city` | `String` | `Paris, FR` | Ciudad | Ciudad para el pronóstico meteorológico (hereda automáticamente `city` de la instancia `weather` si se deja por defecto). |
| `weather_api_key` | `String` | `""` | Clave API opcional | Clave API opcional de OpenWeatherMap (hereda `api_key` de la instancia `weather` si está vacía, y recurre automáticamente al servicio gratuito Open-Meteo sin clave). |
| `refresh_interval` | `Options` | `10` | `1`, `5`, `10`, `15`, `30`, `60` min | Frecuencia de actualización en segundo plano para el clima y mercados. |
| `show_markets` | `bool` | `true` | `true`, `false` | Muestra el teletipo bursátil y cripto en tiempo real. |
| `tracked_markets` | `String` | `BTC,ETH,SOL,NVDA` | Símbolos | Símbolos bursátiles y cripto separados por comas. |
| `show_sysinfo` | `bool` | `true` | `true`, `false` | Muestra métricas de CPU, RAM y Wi-Fi. |
| `show_date` | `bool` | `true` | `true`, `false` | Muestra la insignia de fecha. |
| `show_seconds` | `bool` | `true` | `true`, `false` | Muestra los segundos del reloj. |
| `smooth_seconds` | `bool` | `true` | `true`, `false` | Segundero de barrido continuo frente a salto por segundo. |
| `offset_x` | `int` | `0` | `-64` a `64` | Desplazamiento horizontal en píxeles. |
| `offset_y` | `int` | `0` | `-32` a `32` | Desplazamiento vertical en píxeles. |

### Motor: `crypto`
| Campo | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `symbols` | `String` | `BTC,ETH` | Separados por comas | Símbolos de criptomonedas a monitorear (CoinGecko / Binance). |
| `show_chart` | `bool` | `true` | `true`, `false` | Mostrar el gráfico sparkline histórico. |
| `chart_timeframe` | `Options` | `daily` | `hourly`, `daily`, `weekly`, `monthly` | Intervalo temporal para el historial de precios. |
| `page_seconds` | `int` | `5` | `3` a `30` | Segundos de permanencia en cada página antes de alternar. Como `crypto` es autónomo (`self_paced`), este tiempo por página controla la duración completa de la ranura de rotación para mostrar todas las criptomonedas configuradas antes de avanzar. |
| `currency` | `Options` | `USD` | `USD`, `EUR`, `GBP`, `JPY` | Moneda de comparación y símbolo de visualización (`$`, `€`, `£`, `¥`). |
| `cache_ttl_min` | `int` | `1` | `1` a `60` | Minutos de caché para la cotización. |

### Motor: `stock`
| Campo | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `symbols` | `String` | `AAPL,NVDA,TSLA` | Separados por comas | Tickers bursátiles a monitorear (Yahoo Finance). |
| `show_chart` | `bool` | `true` | `true`, `false` | Mostrar el gráfico sparkline histórico. |
| `chart_timeframe` | `Options` | `daily` | `hourly`, `daily`, `weekly`, `monthly` | Intervalo temporal para el historial de precios. |
| `page_seconds` | `int` | `5` | `3` a `30` | Segundos de permanencia en cada página antes de alternar. Como `stock` es autónomo (`self_paced`), este tiempo por página controla la duración completa de la ranura de rotación para mostrar todas las acciones configuradas antes de avanzar. |
| `currency` | `Options` | `USD` | `USD`, `EUR`, `GBP`, `JPY` | Moneda de comparación y símbolo de visualización (`$`, `€`, `£`, `¥`). |
| `cache_ttl_min` | `int` | `1` | `1` a `60` | Minutos de caché para la cotización. |

### Motor: `gnews` (Noticias en Vivo y Ticker GNews)
| Campo | Tipo | Predeterminado | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `api_key` | `String` | `""` | Clave válida | Clave API de GNews.io (opcional; usa noticias de demostración si está vacía). |
| `category` | `Options` | `technology` | `general`, `world`, `nation`, `business`, `technology`, `entertainment`, `sports`, `science`, `health` | Categoría temática principal. |
| `keywords` | `String` | `""` | Texto / Consulta | Palabras clave de búsqueda o etiquetas personalizadas (ej. `ai OR arcade`). |
| `lang` | `Options` | `auto` | `auto`, `en`, `fr`, `es`, `de`, `it`, `pt`, `nl`, `ru`, `zh`, `ja` | Idioma de las noticias (`auto` sincroniza con el sistema). |
| `country` | `Options` | `auto` | `auto`, `us`, `fr`, `gb`, `es`, `de`, `ca`, `it`, `jp`, `au`, `br`, `in` | Edición regional por país. |
| `max_articles` | `int` | `5` | `3` a `15` | Cantidad máxima de artículos almacenados en caché y seleccionados en orden aleatorio sin repetición entre ranuras de rotación. |
| `articles_per_rotation` | `int` | `2` | `1` a `15` | Rotación con ritmo propio: cantidad de artículos aleatorios a desplazar por completo (`PauseStart` -> `Scrolling` -> `PauseEnd`) antes de avanzar la rotación. |
| `requests_per_day` | `int` | `10` | `1` a `100` | Total de solicitudes API por 24 horas (plan gratuito: máx. 100). |
| `force_refresh` | `bool` | `false` | `true`, `false` | Purga la caché de noticias y consulta inmediatamente la API. |
| `cache_ttl_min` | `int` | `30` | `5` a `120` | Intervalo de refresco de la caché en red (minutos). |
| `display_mode` | `Options` | `smooth_scroll` | `smooth_scroll`, `serpentine`, `vertical_crawl`, `static_paged` | Modo de animación (desplazamiento continuo derecha a izquierda, flujo serpentina arcade, desplazamiento vertical o paginación fija). |
| `scroll_speed` | `int` | `3` | `1` a `10` | Velocidad de desplazamiento del teletipo (1: Lento a 10: Rápido). |
| `pause_start_sec` / `scroll_pause_start_ms` | `int` | `2` / `1200` | `0` a `10` s (`0` a `4000` ms) | Tiempo de pausa inicial antes de comenzar el desplazamiento del artículo. |
| `pause_end_sec` / `scroll_pause_end_ms` | `int` | `2` / `1000` | `0` a `10` s (`0` a `4000` ms) | Tiempo de pausa final al terminar el artículo antes de cambiar. |
| `article_duration_sec` | `int` | `12` | `5` a `60` | Duración de visualización de respaldo por artículo en segundos. |
| `theme` | `Options` | `category_dynamic` | `category_dynamic`, `breaking_crimson`, `cyberpunk`, `monochrome_paper` | Esquema de colores visual. |
| `show_title` | `bool` | `false` | `true`, `false` | Incluye el titular del artículo en el texto desplazado. |
| `show_description` | `bool` | `false` | `true`, `false` | Incluye el resumen / entradilla del artículo en el texto desplazado. |
| `show_content` | `bool` | `true` | `true`, `false` | Incluye el cuerpo del artículo en el texto desplazado (con respaldo automático a descripción/título si está vacío). |
| `show_category_badge` | `bool` | `true` | `true`, `false` | Muestra la píldora de categoría en color (`[TECH]`, `[WORLD]`, etc.). |
| `show_source` | `bool` | `true` | `true`, `false` | Muestra el nombre de la fuente de noticias (`BBC News`, `Reuters`, etc.). |
| `show_time_ago` | `bool` | `true` | `true`, `false` | Muestra la antigüedad relativa (`5m ago`, `2h ago`). |
| `show_beacon` | `bool` | `true` | `true`, `false` | Muestra la baliza luminosa de directo parpadeante. |
| `show_progress_dots` | `bool` | `true` | `true`, `false` | Muestra los puntos de progreso (`● ○ ○ ○ ○`). |

### Motor: `weather`
| Campo | Tipo | Predeterminado | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `api_key` | `String` | `""` | Clave API gratuita | Clave API de OpenWeatherMap (gratis en [openweathermap.org](https://home.openweathermap.org/users/sign_up)). |
| `city` | `String` | `""` | Texto | Ubicación de la ciudad para el pronóstico (ver guía abajo). |
| `units` | `Options` | `metric` | `metric`, `imperial` | Unidad de temperatura: `metric` para Celsius (°C) o `imperial` para Fahrenheit (°F). |
| `offset_x` | `int` | `0` | `-64` a `64` | Desplazamiento horizontal de píxeles. |
| `offset_y` | `int` | `0` | `-32` a `32` | Desplazamiento vertical de píxeles. |

En paneles de 128x32 y 256x64 las páginas del tiempo usan el mismo diseño que el firmware ESP32: icono, luego día y condición (formas largas si caben) y luego temperaturas alineadas a la derecha. En °F la máxima se muestra encima de la mínima (convención estadounidense). El idioma de los días sigue `system.lang` (`en`, `fr`, `es`).

#### Cómo formatear el campo `city` en OpenWeatherMap
OpenWeatherMap utiliza el código de país ISO 3166 (y el código de estado de 2 letras para EE. UU.):
* **Ubicaciones Internacionales:** Use `Ciudad,CodigoPais` (ej. `Paris,FR`, `London,GB`, `Tokyo,JP`, `Montreal,CA`).
* **Ubicaciones en Estados Unidos:** Use `Ciudad,CodigoEstado,CodigoPais` (ej. `Tucson,AZ,US`, `Miami,FL,US`, `Dallas,TX,US`).
* **Dónde buscar el nombre exacto:** Vaya a [openweathermap.org](https://openweathermap.org) y busque su ciudad.

### Motor: `system_info` (Monitor de Sistema)
| Campo | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `theme` | `Options` | `0` | `0` a `2` | Diseño visual: `0` = Barras y Medidores HUD, `1` = Cyberpunk Neon, `2` = Cuadrícula compacta (2x2). |
| `show_cpu` | `bool` | `true` | `true`, `false` | Muestra el porcentaje y medidor de carga de CPU (CPU %). |
| `show_ram` | `bool` | `true` | `true`, `false` | Muestra el porcentaje y medidor de memoria RAM (RAM %). |
| `show_temp` | `bool` | `true` | `true`, `false` | Muestra la temperatura de hardware del SoC (escala dinámica verde/ámbar/rojo). |
| `show_uptime` | `bool` | `true` | `true`, `false` | Muestra el contador de tiempo de actividad del sistema (Uptime). |
| `temp_unit` | `Options` | `C` | `C`, `F` | Unidad de temperatura: Celsius (`C`) o Fahrenheit (`F`). |
| `offset_x` | `int` | `0` | `-64` a `64` | Desplazamiento horizontal en píxeles. |
| `offset_y` | `int` | `0` | `-32` a `32` | Desplazamiento vertical en píxeles. |

> [!NOTE]
> **Overlay de Luchadores M.U.G.E.N (`fighter`):** A diferencia de los motores de rotación independientes, `fighter` es un renderizador de superposición transversal sobre pantallas inactivas compatibles (como `clock` y `date`). Se configura globalmente en el bloque `"system"` (`idle_fighter_enabled`, `idle_fighter_interval`, `idle_fighter_speed` — ver §4) y se activa por ranura de rotación mediante `rotation[].overlays.fighter` (ver §7).

### Motor: `google_cast` (Google Home / Nest Audio)
| Campo | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `device_ip` | `String` | `""` | IP estática de su altavoz Google Home / Nest Audio. Deje en blanco para descubrimiento mDNS automático en la red local. |
| `device_name` | `String` | `""` | Filtro por nombre del dispositivo (ej. `Salón`) durante el escaneo automático en la LAN. |
| `show_album_art` | `bool` | `true` | Descarga y muestra la carátula del álbum en el lado izquierdo de la matriz. |
| `show_progress` | `bool` | `true` | Muestra la barra de progreso de reproducción en la parte inferior. |
| `show_visualizer` | `bool` | `true` | Muestra un ecualizador de frecuencias de audio animado durante la reproducción. |
| `show_volume` | `bool` | `true` | Muestra el porcentaje de volumen actual del altavoz Google Nest. |

### Motor: `spotify` (Reproductor Oficial Spotify)
| Campo | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `client_id` | `String` | `""` | Su Client ID de Spotify Developer API. |
| `client_secret` | `String` | `""` | Su Client Secret de Spotify Developer API (opcional para PKCE). |
| `refresh_token` | `String` | `""` | Su Refresh Token OAuth2 de Spotify para sincronización continua de reproducción. |
| `show_album_art` | `bool` | `true` | Descarga y muestra la carátula de álbum a todo color de Spotify. |
| `show_progress` | `bool` | `true` | Muestra la barra de progreso temporal de la pista en la parte inferior. |
| `show_visualizer` | `bool` | `true` | Muestra un ecualizador de audio animado durante la reproducción. |
| `show_volume` | `bool` | `true` | Muestra el porcentaje de volumen de reproducción de Spotify activo. |

### Motor: `gifs`
| Campo | Tipo | Predeterminado | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `playlists` | `String` (Multi) | `""` | Opciones desde `/api/playlists` | Carpetas / Listas de reproducción de GIFs activas para rotar (separadas por comas). |

### Motor: `message`
| Campo | Tipo | Predeterminado | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `text` | `String` | `ArcadeMatrix` | Texto | Texto del mensaje o cartel a mostrar. |
| `color` | `String` | `#ffffff` | Color Hex | Color del texto en formato `#RRGGBB`. |
| `size` | `int` | `1` | `1` a `4` | Multiplicador de escala de la fuente. |
| `direction` | `Options` | `rtl` | `rtl`, `ltr`, `static` | Dirección de desplazamiento o visualización estática. |
| `speed` | `int` | `50` | `10` a `200` | Milisegundos por actualización de píxel (menor = más rápido; ignorado en estático). |

### Motor: `marquee`
| Campo | Tipo | Predeterminado | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `file_path` | `FileAsset` | `data/marquees/marquee.gif` | `.gif,.png,.jpg,.jpeg` | Ruta al archivo GIF o imagen de marquesina (también recibe marquesinas Pixelcade / Recalbox / Batocera en directo mediante MQTT o HTTP). |
| `speed_multiplier` | `Float` | `1.0` | `0.25` a `3.0` | Factor de velocidad de reproducción de la animación. |
| `fit_mode` | `Options` | `fit` | `fit`, `center`, `stretch` | Modo de ajuste de escala en pantalla. |

### Motor: `mqttdata` (MQTT Data)
| Campo | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `topics` | `String` | `""` | Hasta 6 topics MQTT completos, separados por comas. Cada topic es una página. |

Todo lo demás viene de cada mensaje retained: su `type` (`value`, `table`, `graph`, `weather`), su tiempo en pantalla (`seconds`) y su contenido. La pantalla se mantiene un ciclo completo de sus páginas. Formatos, límites y avisos: [MQTT_DATA_CONTRACT_ES.md](MQTT_DATA_CONTRACT_ES.md); blueprints de Home Assistant: [HOME_ASSISTANT_ES.md](HOME_ASSISTANT_ES.md).

### Motores: `retro_games`, `movie_showcase`, `series_showcase`, `anime_showcase` (DMD Media Showcase)
> [!IMPORTANT]
> Estos 4 motores Showcase **funcionan exclusivamente con la aplicación complementaria [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase) instalada en otra máquina de la misma red local** (Raspberry Pi, NAS, servidor Docker o PC). La conexión al servidor se configura una sola vez de forma global en el bloque raíz `showcase` de `config.json` (o mediante la tarjeta unificada **Showcase Server** en la pestaña Settings de la Web UI).

| Campo Raíz `showcase` | Tipo | Por defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `showcase.enabled` | `bool` | `false` | Interruptor de activación global (desactivado por defecto para evitar peticiones de red innecesarias si `dmd_media_showcase` no está instalado). |
| `showcase.server_url` | `String` | `"http://dmdmediashowcase.local:8890"` | URL HTTP pre-rellenada (autodescubrimiento mDNS) de su servidor **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en la red local (verificada por el indicador **`🟢 Comunicación OK`** en la Web UI). |
| `showcase.transport_mode` | `Options` | `mqtt_udp` | Protocolo de transporte (`mqtt_udp` para notificaciones MQTT + streaming UDP, o `http_poll` para sondeo HTTP directo). |
| `showcase.use_showcase_broker` | `bool` | `true` | Conecta automáticamente al broker MQTT alojado en el servidor Showcase (`<server_ip>:1883`). |
| `showcase.mqtt_broker_source` | `Options` | `global` | Fuente del broker MQTT cuando `use_showcase_broker` es `false` (`global` usa `mqtt.broker`, `custom` usa `mqtt_custom_url`). |
| `showcase.mqtt_custom_url` | `String` | `""` | URL personalizada del broker MQTT (ej. `mqtt://192.168.1.200:1883`) cuando `mqtt_broker_source` es `custom`. |

| Campo de Instancia (`retro_games`, `movie_showcase`, `series_showcase`, `anime_showcase`) | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `text_scroll_speed` | `Options` | `4` | `1` a `10` (`slow`, `normal`, `fast`) | Velocidad de lectura del desplazamiento completo de la sinopsis en la tarjeta de información (`1` = Lento .. `10` = Turbo). |
| `jacket_panorama` | `bool` | `true` | `true`, `false` | Desplaza verticalmente la portada/póster a ancho completo después de la tarjeta de información. |
| `marquee_panorama` | `bool` | `false` | `true`, `false` | Desplaza verticalmente la marquesina arcade o el banner después del póster. |
| `snapshot_panorama_count` | `int` | `0` | `0` a `5` | Capturas adicionales para desplazar de arriba a abajo (`0`..`5`). |
| `video_max_duration_s` | `int` | `8` | `2` a `120` | Segundos máximos para el clip de vídeo RGB565. |
| `video_fps` | `int` | `15` | `8` a `60` | Velocidad de fotogramas objetivo para los clips de vídeo RGB565 transmitidos. |
| `video_mode` | `Options` | `auto_action` | `auto_action`, `panorama`, `center_crop` | Modo de encuadre de vídeo impulsado por `dmd_gif_converter` (`auto_action` IA Let Me Handle It, `panorama` barrido vertical, `center_crop`). |
| `show_poster` | `bool` | `true` | `true`, `false` | Muestra la miniatura ajustada en la tarjeta. |
| `show_synopsis` | `bool` | `true` | `true`, `false` | Desplaza el resumen del argumento traducido en la tarjeta. |
| `show_video` | `bool` | `true` | `true`, `false` | Transmite el clip de vídeo RGB565 si está disponible. |
| `color_boost` | `Options` | `auto` | `auto`, `pixel_art`, `anime`, `cinema` | Perfil de colorimetría LED HUB75 (`auto` IA Let Me Handle It Smart Color Boost, o perfil fijo `pixel_art`, `anime`, `cinema`). |
| `lang` | `Options` | `system` | `system,en,fr,es,de,it` | Idioma de títulos y sinopsis (`system` sincroniza con el idioma configurado en el DMD). |
| `systems` | `List` | `""` | Dinámico (`/api/v1/games/filters`) | (`retro_games` únicamente) Filtrar por sistemas arcade/consola (dejar vacío para todos). |
| `genres` | `List` | `""` | Dinámico (`/api/v1/{domain}/filters`) | Filtrar por géneros obtenidos dinámicamente del servidor Showcase. |
| `decades` | `List` | `""` | Dinámico (`/api/v1/{domain}/filters`) | Filtrar por décadas obtenidas dinámicamente del servidor Showcase. |
| `video_type` | `Options` | `any` / `opening` | `any`, `trailer`, `scene`, `opening`, `ending` | (`movie_showcase`, `series_showcase`, `anime_showcase`) Tipo de clip de vídeo preferido. |

### Motor: `agenda` (Agenda Inteligente iCal / `.ics`)
| Campo | Tipo | Por defecto | Opciones | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `ics_url_1` | `String` | `""` | URL `.ics` / `webcal://` | URL iCal / `.ics` del calendario principal (Google, Apple iCloud, Outlook, Nextcloud). |
| `ics_label_1` | `String` | `"Perso"` | Texto | Etiqueta corta del calendario principal. |
| `ics_color_1` | `String` | `"#00E5FF"` | Color Hex | Color de acento del calendario principal. |
| `ics_url_2` | `String` | `""` | URL `.ics` / `webcal://` | URL iCal / `.ics` opcional del segundo calendario fusionado cronológicamente. |
| `ics_label_2` | `String` | `"Pro"` | Texto | Etiqueta corta del segundo calendario. |
| `ics_color_2` | `String` | `"#FFB300"` | Color Hex | Color de acento del segundo calendario. |
| `view_mode` | `Options` | `auto` | `auto,multiday_scroll,cards,split_deck,ticker` | Diseño visual: Auto, Desplazamiento Vertical Multidía, Tarjetas Deslizantes, Doble Panel o Ticker Horizontal. |
| `theme` | `Options` | `cyber_arcade` | `cyber_arcade,amber_dmd,matrix_green,snes_rpg,minimal_clean` | Paleta de colores y estilo de marco para la agenda. |
| `scroll_speed` | `Options` | `normal` | `slow,normal,fast` | Velocidad de desplazamiento vertical multidía, del ticker horizontal y de títulos largos. |
| `slide_duration_sec` | `int` | `5` | `3` a `20` | Segundos por tarjeta o página al alternar eventos de varios días. |
| `cache_ttl_min` | `int` | `60` | `15` a `1440` | Intervalo de sincronización `.ics` en minutos (caché binaria `data/cache/agenda_<id>.bin`). |
| `horizon_days` | `int` | `7` | `1` a `30` | Horizonte de previsión en días. |
| `events_shown` | `int` | `5` | `1` a `8` | Número máximo de eventos mostrados en el horizonte multidía. |
| `show_relative_time` | `bool` | `true` | `true`, `false` | Muestra cuentas regresivas relativas (ej. `EN 12 MIN`, `+3D`). |
| `show_badges` | `bool` | `true` | `true`, `false` | Muestra las insignias de origen (`[Perso]`, `[Pro]`) junto a los eventos. |
| `empty_behavior` | `Options` | `chill` | `chill`, `skip` | Sin eventos: `chill` muestra la escena `FREE PLAY` con Metool dormido; `skip` salta inmediatamente al siguiente turno. |
| `imminent_min` | `int` | `15` | `0` a `60` | Minutos antes del inicio de un evento para activar la alerta inminente (`EN X MIN`). |
| `fun_sprites` | `bool` | `true` | `true`, `false` | Muestra iconos pixel-art contextuales (Cumpleaños, Reunión, Médico, Restaurante, Deporte, Viaje, Gaming). |

---

*Nota: Todos los esquemas se pueden consultar en vivo en formato JSON mediante `GET /api/engines`.*
