# ArcadeMatrix RPi 🍓👾

🇬🇧 [English](README.md) | 🇫🇷 [Français](README_FR.md) | 🇪🇸 Español

[![Portal Web Raspberry Pi](https://img.shields.io/badge/Portal%20Web-Im%C3%A1genes%20SD%20y%20Gu%C3%ADa-00E5FF?style=for-the-badge&logo=raspberrypi&logoColor=black)](https://red77290.github.io/ArcadeMatrix_RPI/)
[![Comunidad Telegram](https://img.shields.io/badge/Telegram-Comunidad-2CA5E0?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/+DrSdAO8UMUViNmE0)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Apoyar-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

📺 **Demo en Vídeo:** https://youtu.be/vAK880Io8yo?si=KSieTymlE7fLyZQs

Implementación nativa en **Rust** de **ArcadeMatrix** para **Raspberry Pi** (Pi Zero / 1 / 2 / 3 / 4 / Zero 2 W) que controla matrices LED RGB **HUB75** mediante HAT Adafruit, Joy-IT o cableado personalizado a 60 FPS.

> [!IMPORTANT]
> ### 🚀 ¿Primera vez aquí? Empieza en el Portal Web de ArcadeMatrix RPi
> Imágenes SD listas para flashear, guía ilustrada y seguimiento de versiones están en un solo lugar:
>
> 👉 **[🌐 Abrir el Portal Web (`red77290.github.io/ArcadeMatrix_RPI`)](https://red77290.github.io/ArcadeMatrix_RPI/)** — **Imágenes SD y Auto-Installer** · **Guía para Principiantes** · **Changelog Visual** · **Estadísticas de Flota**
>
> 👉 **[📖 Leer la Guía de Inicio Rápido (`docs/QUICKSTART_ES.md`)](docs/QUICKSTART_ES.md)** — Flasheo de MicroSD, unidad USB `DATA` (Windows/macOS), configuración Wi-Fi, actualizaciones OTA y herramientas complementarias.

---

## Índice

- [Inicio rápido: imagen precompilada (Recomendado)](#inicio-rápido-imagen-precompilada-recomendado)
- [Motores integrados y relojes retro](#motores-integrados-y-relojes-retro)
- [Ecosistema opcional](#ecosistema-opcional)
- [Índice de documentación](#índice-de-documentación)
- [Agradecimientos, apoyo y licencia](#agradecimientos-apoyo-y-licencia)

---

## Inicio rápido: imagen precompilada (Recomendado)

| Paquete | Recomendado para | Descargar |
| :--- | :--- | :--- |
| **Imagen 64-bits (`aarch64`)** | Raspberry Pi 3, 4, 5*, Zero 2 W | [⬇️ Descargar Imagen 64-bits](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_aarch64.img.xz) |
| **Imagen 32-bits (`armhf`)** | Raspberry Pi 1, 2, Zero (todos los modelos) | [⬇️ Descargar Imagen 32-bits](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_armhf.img.xz) |
| **Herramientas (`ArcadeMatrix-tools.zip`)** | Sync Recalbox/Batocera/RetroPie, extractor MUGEN y Home Assistant | [⬇️ Descargar Herramientas](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip) |

> [!NOTE]
> **Tarjeta MicroSD: `16 GB` reales mínimo (`>= 15,1 GB`) — `32 GB` muy recomendable.** *(⚠️ En Raspberry Pi 5, `rpi-rgb-led-matrix` no soporta el chip GPIO RP1 de forma nativa: se requiere una placa adaptadora activa para Pi 5 — ver [Hardware y Wi-Fi](docs/HARDWARE_AND_WIFI_ES.md)).*

1. **Flashea el archivo `.img.xz` directamente** con **[Raspberry Pi Imager](https://www.raspberrypi.com/software/)** *(responde **«No»** a los ajustes personalizados del OS)* o **[Balena Etcher](https://etcher.balena.io/)**.
2. **Desconecta y vuelve a insertar la tarjeta SD** en tu PC/Mac: aparecerá una unidad USB **`DATA`** (exFAT) *(pulsa **Cancelar** si Windows propone formatear la partición Linux — ver [solución de problemas unidad `DATA` en Windows](docs/QUICKSTART_ES.md))*.
3. **Edita `config.json`** en la unidad **`DATA`** para introducir tu Wi-Fi (`ssid` / `password`) y el tamaño de tu matriz.
4. **Inserta la tarjeta SD en tu Raspberry Pi y enciéndela**: la IP se muestra 5 segundos en la matriz; abre **`http://<IP>:8080`** para controlarlo todo (incluidas actualizaciones OTA).

---

## Motores integrados y relojes retro

### Vista previa de los relojes retro-gaming

| Metal Slug | Castlevania | Super Mario Bros | Pac-Man |
| :---: | :---: | :---: | :---: |
| ![Metal Slug](docs/assets/clocks/poster_metal_slug.png) | ![Castlevania](docs/assets/clocks/poster_castlevania.png) | ![Super Mario Bros](docs/assets/clocks/poster_super_mario.png) | ![Pac-Man](docs/assets/clocks/poster_pacman.png) |

👉 **[Ver la galería completa de los 10 relojes retro (`docs/CLOCKS_GALLERY_ES.md`)](docs/CLOCKS_GALLERY_ES.md)**

### Catálogo de motores

| Motor / ID | Simulación de Hardware | Descripción y Características Clave |
| :--- | :---: | :--- |
| **Desk Master Dashboard**<br>`dashboard` | <img src="docs/assets/engines/engine_dashboard.png" width="240" alt="Motor Dashboard"> | Reloj de escritorio horizontal completo con esfera analógica en pixel-art, segundero fluido, relojes mundiales, clima en vivo OpenWeatherMap y teletipo en directo de criptomonedas Binance y acciones Yahoo Finance. |
| **Reloj Retro Gaming**<br>`clock` | <img src="docs/assets/engines/engine_clock.png" width="240" alt="Reloj Retro"><br><br>[👉 **Ver galería de 10+ relojes retro ➔**](docs/CLOCKS_GALLERY_ES.md) | Colección exclusiva de relojes animados de arcade y consolas retro (Metal Slug, Castlevania, Mario, Mega Man, Sonic, Pokédex, Pac-Man, Tetris, Reloj Mundial, Lluvia Matrix...) con sprites 100 % fieles al píxel original. |
| **Luchadores Arcade M.U.G.E.N**<br>`fighter` *(Overlay Transversal)* | <img src="docs/assets/engines/engine_fighter.png" width="240" alt="Motor Luchadores"> | Renderizador de superposición transversal (`system.idle_fighter_enabled`, no un ID de motor de rotación independiente) con auténticos sprites de juegos de lucha retro (Street Fighter, King of Fighters, etc.), barras de vida en tiempo real, escenarios personalizados y combates automáticos de CPU sobre relojes y fecha. |
| **Spotify Now Playing**<br>`spotify` | <img src="docs/assets/engines/engine_spotify.png" width="240" alt="Motor Spotify"> | Visualización en tiempo real de la pista en reproducción con carátula a todo color, desplazamiento artista/título, barras de ecualizador animadas y barra de progreso. |
| **Google Cast & Nest**<br>`google_cast` | <img src="docs/assets/engines/engine_googlecast.png" width="240" alt="Motor Google Cast"> | Descubrimiento automático mDNS de dispositivos Google Home / Nest Audio con carátulas de streaming, volumen y progreso de reproducción en vivo. |
| **Ticker y Gráfico Cripto**<br>`crypto` | <img src="docs/assets/engines/engine_crypto.png" width="240" alt="Motor Cripto"> | Precios en vivo de Binance / CoinGecko, indicador de variación en 24h y gráficos sparkline históricos en tiempo real con caché TTL inteligente. |
| **Ticker de Mercado de Valores**<br>`stock` | <img src="docs/assets/engines/engine_stock.png" width="240" alt="Motor Bolsa"> | Cotizaciones en tiempo real de Yahoo Finance, indicadores de 1D % y gráficos sparkline intradiarios para acciones y ETFs de NASDAQ/S&P. |
| **Pronóstico del Clima**<br>`weather` | <img src="docs/assets/engines/engine_weather.png" width="240" alt="Motor Clima"> | Condiciones exteriores en vivo, temperaturas máximas/mínimas, humedad, viento e iconos retro animados mediante OpenWeatherMap y Open-Meteo. |
| **HUD de Telemetría del Sistema**<br>`system_info` | <img src="docs/assets/engines/engine_sysinfo.png" width="240" alt="Motor SysInfo"> | Monitor de doble columna en tiempo real de uso de CPU (%), RAM (%), temperatura del hardware SoC Raspberry Pi (°C/°F) y tiempo de actividad con barras de colores. |
| **Ticker de Noticias en Vivo**<br>`gnews` | <img src="docs/assets/engines/engine_gnews.png" width="240" alt="Motor GNews"> | Titulares de última hora en tiempo real con etiquetas temáticas (`[TECH]`, `[MUNDO]`, `[ECON]`), baliza luminosa parpadeante de emisión en directo y teletipo fluido a 60 FPS. |
| **Home Assistant y MQTT**<br>`mqttdata` | <img src="docs/assets/engines/engine_mqttdata.png" width="240" alt="Motor MQTT Data"> | Paneles de Home Assistant, valores de sensores, gráficos históricos de 24h y pronósticos locales emitidos por MQTT con blueprints listos para usar. |
| **Retro Games Showcase**<br>`retro_games` | <img src="docs/assets/engines/engine_retrogames.png" width="240" alt="Motor Retro Games Showcase"> | Transmite portadas de consolas y recreativas retro, insignias de sistemas, sinopsis traducidas y vídeos de gameplay RGB565 a 30 FPS.<br>✨ **Mediante la app complementaria [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en tu red local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, ejecutar y listo). |
| **Movie Showcase**<br>`movie_showcase` | <img src="docs/assets/engines/engine_movieshowcase.png" width="240" alt="Motor Movie Showcase"> | Vitrina de cine que transmite pósters de películas TMDB/TVDB, calificaciones, sinopsis traducidas y tráilers de vídeo RGB565 a 30 FPS.<br>✨ **Mediante la app complementaria [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en tu red local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, ejecutar y listo). |
| **Series Showcase**<br>`series_showcase` | <img src="docs/assets/engines/engine_seriesshowcase.png" width="240" alt="Motor Series Showcase"> | Vitrina de series de TV que muestra pósters de series, año de estreno, calificaciones por estrellas, sinopsis traducidas y tráilers RGB565 a 30 FPS.<br>✨ **Mediante la app complementaria [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en tu red local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, ejecutar y listo). |
| **Anime Showcase**<br>`anime_showcase` | <img src="docs/assets/engines/engine_animeshowcase.png" width="240" alt="Motor Anime Showcase"> | Vitrina de anime y manga impulsada por AniList/Jikan/Kitsu con portadas, sinopsis traducidas y avances de vídeo RGB565 a 30 FPS.<br>✨ **Mediante la app complementaria [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en tu red local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, ejecutar y listo). |
| **Reproductor de GIFs Animados**<br>`gifs` | <img src="docs/assets/engines/engine_gif.png" width="240" alt="Motor GIF"> | Reproducción fluida a 60 FPS de animaciones retro y listas de reproducción con aceleración de presentación de líneas de copia cero. |
| **Pancarta de Texto Desplazable**<br>`message` | <img src="docs/assets/engines/engine_message.png" width="240" alt="Motor Mensaje"> | Letreros de matriz de puntos personalizables con tipografía ámbar brillante, múltiples direcciones de desplazamiento y activadores de API REST. |
| **Marquesina de Recreativa Arcade**<br>`marquee` | <img src="docs/assets/engines/engine_marquee.png" width="240" alt="Motor Marquesina"> | Muestra marquesinas oficiales de juegos arcade iluminadas mediante integración Pixelcade para sistemas Batocera, Recalbox y RetroPie. |
| **Calendario y Fecha**<br>`date` | <img src="docs/assets/engines/engine_date.png" width="240" alt="Motor Fecha"> | Fecha en tamaño grande con diseño arcade, sombras proyectadas 3D estilo Capcom/Nintendo, soporte multilingüe (ES, EN, FR) y sincronización NTP. |
| **Agenda Inteligente (iCal / .ics)**<br>`agenda` | <img src="docs/assets/engines/engine_agenda.png" width="240" alt="Motor Agenda"> | Sincronización de hasta 2 calendarios RFC 5545 `.ics` / `webcal://` (Google, Apple iCloud, Outlook, Nextcloud) con caché binaria persistente en SD (`agenda_<id>.bin`), iconos pixel-art contextuales, alertas inminentes y modo chill `FREE PLAY` con Metool dormido. |
| **High Scores y RetroAchievements**<br>`sync_celebration` | <img src="docs/assets/engines/engine_sync_celebration.png" width="240" alt="Motor Sync Celebration"> | Podios de récords arcade `Hall of Fame`, barras de XP `RetroAchievements` estilo RPG y celebraciones preventivas a 60 FPS (`Prioridad 55`) con fuegos artificiales `Q8.8` y cameo de héroe al desbloquear un logro o batir un récord Top 3 en Recalbox, Batocera o RetroPie. |
| **Rótulo Arcade Vintage (`VSG1`)**<br>`sign` | **Vectorial 60 FPS y Neón/Fibra 3D** | Motor vectorial en tiempo real `VSG1` bimodo (rotación multi-instancia + estudio dedicado `🪧 Rótulos` en preempción DMD de prioridad máxima `Prioridad 95`) que recrea rótulos icónicos de salones arcade y editores (Sega, Nintendo, Mikado, Taito, Cave, Capcom, SNK, PlayStation, Xbox...) con extrusión 3D monolítica (`spin360`, `gimbal`, `cube4`), ruedas dicróicas de fibra óptica, gas neón con cebador de balasto y sincronización del catálogo de GitHub en 1 clic.<br>✨ **Diseña y exporta tus propios rótulos `.vsg` en [ArcadeMatrix Sign Studio](https://red77290.github.io/arcadematrix_sign_studio/)**. |

> [!NOTE]
> **Aviso sobre el renderizado de hardware:** Las capturas de pantalla, vistas previas de motores y posters de relojes presentados en esta documentación son simulaciones de software de alta fidelidad diseñadas para ilustrar el diseño, las animaciones y la telemetría. El aspecto visual real en un panel físico de matriz LED HUB75 puede variar según el paso de píxel (pitch), el filtro difusor acrílico, el brillo de los LEDs y la iluminación ambiental.

---

## Ecosistema opcional

- **🪧 [ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)**: estudio web de creación de rótulos vectoriales SVG → `VSG1` y simulador de física lumínica a 60 FPS ([abrir estudio en vivo](https://red77290.github.io/arcadematrix_sign_studio/)) con sincronización directa en 1 clic en Raspberry Pi, ESP32 y ESP32-S3.
- **🎬 [DMD Media Showcase](https://github.com/red77290/dmd_media_showcase)**: aplicación complementaria sin configuración (`.exe`, `.dmg`, Linux, Docker) para transmitir en directo (o exportar packs offline a la SD) juegos retro, películas, series y anime sin repeticiones.
- **🕹️ Recalbox, Batocera (`v33+`) y RetroPie**: marquesinas Pixelcade instantáneas (`0 ms`), Showcase en juego (online u offline), récords y celebraciones RetroAchievements con instalación en 1 clic desde la Web UI — **[Guía completa (`docs/FRONTEND_SYNC_ES.md`)](docs/FRONTEND_SYNC_ES.md)**.
- **🏠 Home Assistant**: visualización de sensores, gráficas 24h y clima por MQTT con blueprints listos para usar — **[Guía Home Assistant (`docs/HOME_ASSISTANT_ES.md`)](docs/HOME_ASSISTANT_ES.md)**.

---

## Índice de documentación

| Qué estás buscando | Documentación |
| :--- | :--- |
| **Flashear la tarjeta SD, configurar el Wi-Fi y empezar** | [Guía de Inicio Rápido (`docs/QUICKSTART_ES.md`)](docs/QUICKSTART_ES.md) · [Portal Web RPi](https://red77290.github.io/ArcadeMatrix_RPI/) |
| **Ver los 10 relojes retro temáticos** | [Galería de Relojes (`docs/CLOCKS_GALLERY_ES.md`)](docs/CLOCKS_GALLERY_ES.md) |
| **Añadir GIFs, sprites MUGEN, fuentes `.ttf`, instalación manual / Docker Deploy** | [Medios, Web UI e Instalación Avanzada (`docs/MEDIA_AND_CUSTOMIZATION_ES.md`)](docs/MEDIA_AND_CUSTOMIZATION_ES.md) · [Herramientas (`tools/README_ES.md`)](tools/README_ES.md) |
| **Conectar Recalbox / Batocera / RetroPie y DMD Media Showcase** | [Showcase e Integración de Consolas (`docs/FRONTEND_SYNC_ES.md`)](docs/FRONTEND_SYNC_ES.md) |
| **Integrar Home Assistant (MQTT y blueprints)** | [Guía Home Assistant (`docs/HOME_ASSISTANT_ES.md`)](docs/HOME_ASSISTANT_ES.md) · [Contrato MQTT (`docs/MQTT_DATA_CONTRACT_ES.md`)](docs/MQTT_DATA_CONTRACT_ES.md) |
| **Compatibilidad Raspberry Pi (Pi 1–Pi 5), Wi-Fi / líneas VHS, pipelines y recuperación OTA** | [Hardware, Wi-Fi y Arquitectura (`docs/HARDWARE_AND_WIFI_ES.md`)](docs/HARDWARE_AND_WIFI_ES.md) |
| **Referencia completa de `config.json` y autenticación API** | [Guía de Configuración (`docs/CONFIGURATION_ES.md`)](docs/CONFIGURATION_ES.md) |
| **Compilar en Rust, workspace dev y scripts de despliegue** | [Primeros Pasos Dev (`docs/GETTING_STARTED_ES.md`)](docs/GETTING_STARTED_ES.md) · [Scripts (`docs/SCRIPTS_ES.md`)](docs/SCRIPTS_ES.md) |
| **Arquitectura Rust, paridad ESP32, OpenAPI, ADRs y contribuir** | [Arquitectura (`docs/ARCHITECTURE_ES.md`)](docs/ARCHITECTURE_ES.md) · [Paridad ESP32 (`docs/ARCHITECTURE_PARITY_ES.md`)](docs/ARCHITECTURE_PARITY_ES.md) · [Guía Dev (`docs/DEVELOPER_ES.md`)](docs/DEVELOPER_ES.md) · [OpenAPI (`docs/openapi.yaml`)](docs/openapi.yaml) · [Contribuir (`CONTRIBUTING_ES.md`)](CONTRIBUTING_ES.md) |

---

## Agradecimientos, apoyo y licencia

### Agradecimientos

Un enorme agradecimiento a la comunidad de código abierto y a los creadores de las increíbles bibliotecas que impulsan este proyecto:
- **[rpi-rgb-led-matrix](https://github.com/hzeller/rpi-rgb-led-matrix)** por hzeller (y los bindings de Rust por AidanWallace)
- **[Actix-web](https://github.com/actix/actix-web)** por la rapidísima API web
- **[image-rs](https://github.com/image-rs/image)** por el procesamiento de imágenes
- **[rumqttc](https://github.com/bytebeamio/rumqtt)** por el soporte MQTT
- **[@TooncesToo](https://github.com/TooncesToo)** por desarrollar la API de biblioteca GIF de red, subida de archivos múltiples y gestor de archivos Web UI con soporte de doble orientación tanto en Raspberry Pi como en ESP32.
- ¡Y a toda la comunidad de Rust por crear un ecosistema tan asombroso (Tokio, Serde, reqwest, tracing, etc.)!

¡Un agradecimiento especial al **RPiTeam** por el increíble pack de 600 GIFs!

### Apoya el proyecto

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Invítame%20a%20un%20café-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

Si te gusta este proyecto y deseas brindar tu apoyo, puedes [invitarme a un café en Ko-fi](https://ko-fi.com/red1l). Es totalmente voluntario, sin compromiso ni nada a cambio — ¡un gesto amable que motiva a seguir desarrollando y ayuda a probar en nuevo hardware!

### Licencia
Este proyecto está licenciado bajo la **[Licencia MIT](LICENSE)**.

**En resumen:** eres libre de usar, modificar, distribuir y sublicenciar este software para cualquier propósito, personal o comercial, siempre que se conserve el aviso de derechos de autor y el aviso de permiso originales. Consulta el archivo [LICENSE](LICENSE) completo para más detalles.
