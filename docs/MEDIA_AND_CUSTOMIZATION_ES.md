# Gestión de Medios, Interfaz Web, Instalación Avanzada y Configuración

🇬🇧 [English](MEDIA_AND_CUSTOMIZATION.md) | 🇫🇷 [Français](MEDIA_AND_CUSTOMIZATION_FR.md) | 🇪🇸 Español

## Índice

- [🎨 Gestión de medios](#-gestión-de-medios)
- [🕸️ Interfaz Web](#-interfaz-web)
- [📂 Gestión de medios (GIFs y sprites MUGEN)](#-gestión-de-medios-gifs-y-sprites-mugen)
- [🛠️ Instalación Avanzada](#-instalación-avanzada)
- [⚙️ Configuración avanzada (config.json)](#-configuración-avanzada-configjson)

---

## 🎨 Gestión de medios

La imagen precompilada incluye una **partición DATA dedicada** formateada como exFAT. ¡Eso significa que puedes conectar la tarjeta SD directamente a tu ordenador Windows o Mac para arrastrar y soltar tus archivos sin necesidad de SSH ni FTP!

### Sprites & GIFs
* **`/fighters_32/`** o **`/fighters_64/`**: coloca aquí tus sprites `.fgt` (consulta la sección de sprites MUGEN más abajo).
* **`/gifs/`**: deja tus bucles `.gif` dentro de carpetas aquí.
La interfaz Web analizará automáticamente esas carpetas y te permitirá marcar las que quieras reproducir.

### Fonts
* **`/fonts/`**: deja aquí tus archivos `.ttf`, `.otf` o `.bdf`. 
De forma predeterminada, el proyecto incluye `PressStart2P.ttf`, `VT323.ttf` y `DotGothic16.ttf`.

---

* 🚀 **Rendimiento Nativo en Rust Multiproceso y Gobernanza de Memoria Transparente (`core::memory`)** : motor multiproceso de alto rendimiento basado en Actix-web, reclamación automática de memoria transitoria en cada transición de motor (`ManagedEngineWrapper` + `malloc_trim(0)`), guardián RSS periódico y grupos compartidos acotados de clientes HTTP.

## 🕸️ Interfaz Web
Ve a `http://<YOUR_PI_IP>:8080/` para acceder al panel de control.

La interfaz está alineada con la versión ESP32, y ofrece controles del Dashboard, selección de Playlist, configuración del reloj, ajustes de Showcase Server y MQTT, con controles adicionales para **Gradients** y **Unlimited Sizes**.

---

## 📂 Gestión de medios (GIFs y sprites MUGEN)

### Añadir GIFs
Simplemente deja cualquier archivo `.gif` estándar en el directorio `gifs/`:
```text
ArcadeMatrix_RPi/
└── gifs/
    ├── mario_run.gif
    ├── sonic_wait.gif
    └── ...
```

### Añadir sprites MUGEN
Para lograr un rendimiento perfecto a 60fps y alineaciones exactas de «virtual ground» en enormes plantillas de personajes, el motor Fighter usa archivos `.fgt` preprocesados junto con manifiestos `index.json` / `index.txt`.

> 💡 **Paquetes Listos para Usar (Sin Python):** Descarga **[⬇️ `fighters_32_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_32_rpi.zip)** (`64×32`, `128×32` y TATE vertical) o **[⬇️ `fighters_64_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_64_rpi.zip)** (`128×64` y `256×64` HD) y descomprímelos directamente en la raíz de tu partición **DATA** (`DATA:/fighters_32/` o `DATA:/fighters_64/`).

**Convertir tus propios personajes MUGEN (¡no dejes imágenes sin procesar directamente!):**
Descarga **[`ArcadeMatrix-tools.zip`](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip)** (sin necesidad de descargar el código fuente completo) y usa `mugen_extractor/mugen_extractor.py` (también disponible en `../tools/mugen_extractor/` del repositorio) para procesar tus personajes MUGEN.

El extractor leerá archivos `.sff` y `.air` de MUGEN, calculará las bounding boxes perfectas para evitar el jitter de las animaciones y exportará archivos `.fgt` optimizados directamente a tus carpetas `fighters_32/` y `fighters_64/`.

Consulta `../tools/mugen_extractor/README_ES.md` para ver las instrucciones completas sobre cómo añadir más personajes MUGEN.

---

## 🛠️ Instalación Avanzada

### Opción 2: instalación manual
Si prefieres instalarlo manualmente sobre una **Raspberry Pi OS Lite (64-bit)** recién instalada:
Una vez conectado a tu Raspberry Pi por SSH:

```bash
curl -sSL https://raw.githubusercontent.com/red77290/ArcadeMatrix_RPI/main/autoInstall.sh | bash
```
*(Si el repositorio es privado, primero tendrás que hacer `git clone` manualmente y luego ejecutar `./autoInstall.sh` dentro de la carpeta.)*

El script hará automáticamente lo siguiente:
1. Instalar Rust, Actix-web, image-rs y `build-essential`.
2. Descargar y compilar el driver `hzeller/rpi-rgb-led-matrix`.
3. Configurar `systemd` para iniciar ArcadeMatrix automáticamente al arrancar.

### Opción 3: Smart Deploy a través de ordenador
Si deseas compilar la aplicación en tu propio ordenador (mucho más rápido) y desplegarla automáticamente en la Raspberry Pi, puedes usar los scripts de despliegue inteligente basados en Docker.

**En macOS / Linux:**
```bash
bash scripts/deploy.sh --ip <PI_IP> --user <PI_USER> --pass <PI_PASS>
# Ejemplo: bash scripts/deploy.sh --ip 192.168.1.177 --user pi --pass raspberry
```

**En Windows (PowerShell):**
```powershell
.\scripts\deploy.ps1 -Ip "192.168.1.177" -User "pi" -Pass "raspberry"
```
*El script detectará automáticamente la arquitectura de tu Pi, compilará el binario usando Docker, detendrá el servicio remoto, subirá el archivo y reiniciará la aplicación.*

---

## ⚙️ Configuración avanzada (config.json)

Si prefieres editar los ajustes manualmente en lugar de usar la interfaz Web, puedes editar directamente el archivo `config.json` ubicado en la partición **DATA** de tu tarjeta SD. Esto es especialmente útil para configurar el Wi-Fi antes del primer arranque.

> ℹ️ ArcadeMatrix usa un único **`config.json`** estructurado (el antiguo formato `conf.ini` se ha eliminado). El archivo es **autorreparable**: cualquier clave faltante se recrea con su valor por defecto en el arranque, así que una edición manual parcial siempre es segura.

```json
{
  "matrix": { "width": 64, "height": 32, "chain_length": 1, "mapping": "adafruit-hat",
              "rgb_sequence": "RGB", "slowdown": 2, "disable_hardware_pulsing": false },
  "wifi":   { "ssid": "YourNetwork", "password": "YourPassword", "configured": false,
              "disable_internal": false },
  "mqtt":   { "enabled": false, "broker": "192.168.1.50", "port": 1883 },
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

Puntos clave:
* **`matrix`** — controlador de hardware (tamaño del panel, `mapping`, `rgb_sequence`, `slowdown`, `disable_hardware_pulsing`, ...). Editarlo activa un reinicio automático.
* **`wifi`** — establece `configured: false` para forzar un intento de (re)conexión en el próximo arranque (se vuelve a poner automáticamente en `true` al tener éxito). Usa `disable_internal: true` con un adaptador USB externo.
* **`mqtt`** — sincronización de marquees Recalbox/Batocera (ver más abajo).
* **`system`** — zona horaria, idioma, formato 24h y programación Night/Standby (`night_brightness: 0` apaga completamente el panel).
* **`instances` / `rotation`** — cada motor es una *instancia* autocontenida; `rotation` decide el orden de visualización y el `duration_sec` de cada slot. Editar una instancia desde la interfaz Web se aplica **en vivo, sin reinicio**.
* **`api_auth_enabled` / `api_token`** — cuando está activado, los endpoints sensibles requieren la cabecera `X-API-Token` (ver la nota de API más abajo).

👉 **Referencia completa campo por campo:** [docs/CONFIGURATION_ES.md](CONFIGURATION_ES.md).

### 🔒 Autenticación de la API
`api_auth_enabled` es `false` por defecto para que la interfaz Web incluida funcione inmediatamente. Establécelo en `true` (y copia el `api_token` generado automáticamente) para requerir la cabecera `X-API-Token` en endpoints sensibles como `/api/wifi`, `/api/mqtt/install`, `/api/system/reboot` y `/api/system/shutdown`. Actívalo siempre que el dispositivo sea accesible más allá de una LAN de confianza.
