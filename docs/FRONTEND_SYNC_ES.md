# DMD Media Showcase e Integración de Consolas (Recalbox / Batocera / RetroPie / MiSTer FPGA)

🇬🇧 [English](FRONTEND_SYNC.md) | 🇫🇷 [Français](FRONTEND_SYNC_FR.md) | 🇪🇸 Español

## Índice

- [🎬 Descubrimiento Multimedia Listo para Usar — Cero Configuración (dmd_media_showcase)](#-descubrimiento-multimedia-listo-para-usar--cero-configuración-dmd_media_showcase)
- [🕹️ Integración con Recalbox, Batocera, RetroPie y MiSTer FPGA](#-integración-con-recalbox-batocera-retropie-y-mister-fpga)

---

## 🎬 Descubrimiento Multimedia Listo para Usar — Cero Configuración ([dmd_media_showcase](https://github.com/red77290/dmd_media_showcase))

Los 4 motores Showcase (`retro_games`, `movie_showcase`, `series_showcase`, `anime_showcase`) se apoyan en la aplicación complementaria **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** ejecutada en un equipo de tu red local (PC Windows, Mac, Linux, NAS, Docker u otra Raspberry Pi) para transmitir sin repetición pósters RGB565, panoramas, sinopsis traducidas (`es`, `en`, `fr`, `de`, `it`) y vídeos a 30 FPS sin preparar ningún archivo:
1. **0 configuración — ejecuta la app y funciona al instante:** descarga **[la última release](https://github.com/red77290/dmd_media_showcase/releases/latest)** e inicia directamente **`dmd-media-showcase.exe`** (Windows `.zip`), **`DMD Media Showcase.app`** (macOS `.dmg`), `./start_showcase.sh` (Linux) o el contenedor Docker. Las claves API cifradas y las herramientas ya vienen incluidas, y se anuncia automáticamente como `http://dmdmediashowcase.local:8890`.
2. **Activa el interruptor en el DMD:** en la pestaña **Settings** de la Web UI de ArcadeMatrix (`MQTT & API` -> **🎬 DMD Media Showcase**), la URL `http://dmdmediashowcase.local:8890` ya viene prerrellenada (`showcase.enabled = false` por defecto). Activa **Activar DMD Media Showcase**, guarda los ajustes y comprueba el indicador **`🟢 Comunicación OK (v3.0.0)`**.
3. **Disfruta y explora la app Web cuando quieras:** añade `retro_games`, `movie_showcase`, `series_showcase` o `anime_showcase` en tu rotación (`display_duration_sec` de `15` a `120` segundos, respetado automáticamente para que las secuencias de Póster + Sinopsis + Vídeo nunca se corten prematuramente). Para personalizar el aspecto (Estudio de fichas y simulador LED, etiquetas de sistemas/géneros/décadas, búsqueda bajo demanda, fuentes) o consultar la **monitorización** en vivo, abre la aplicación Web en `http://dmdmediashowcase.local:8890/`.

---

## 🕹️ Integración con Recalbox, Batocera, RetroPie y MiSTer FPGA

ArcadeMatrix es compatible con marquees instantáneos **estilo Pixelcade** al navegar por los menús, presentaciones automáticas **Showcase en Juego** (Ficha Informativa Animada + Panoramas + Vídeo de Gameplay), **Récords Arcade (`Hall of Fame`)**, **tarjetas de progreso de RetroAchievements (`RA`)** y **celebraciones a 60 FPS con fuegos artificiales y héroes (`SyncCelebration`, Prioridad 55)** al desbloquear un logro o batir un récord Top 3 en tu **Recalbox**, **Batocera**, **RetroPie** o **MiSTer FPGA** (`DE10-Nano` / `DE25-Nano`, `/media/fat`).

> [!IMPORTANT]
> **Requisito de versión de Batocera:** La sincronización dinámica de marquesinas durante la navegación por los juegos y sistemas requiere **Batocera v33 o superior** (Batocera introdujo los hooks de script de EmulationStation `game-selected` y `system-selected` en la versión 33). En Batocera v32 y versiones anteriores, solo se admiten los eventos de inicio y parada del juego (`game-start`, `game-end`). Recalbox, RetroPie y MiSTer FPGA son totalmente compatibles.

### ✨ Cómo Funciona en la Práctica
1. **Navegación por Menús (`0 ms` — Marquesina Instantánea)**: Mientras navegas por tus listas de juegos (EmulationStation o el OSD de MiSTer FPGA en `_Arcade` `.mra`, `_Favorites` `.mgl` y `games/<Core>/`), la Raspberry Pi descarga las marquees oficiales de Pixelcade en segundo plano, las almacena en caché en la tarjeta SD y las muestra al instante en tu matriz LED.
2. **Al Iniciar un Juego (Showcase en Juego Fluido)**:
   - En cuanto lanzas un juego (incluidos lanzamientos con **Zaparoo NFC** o **MiSTer Remote**), la **marquesina clásica aparece de inmediato** (sin pantalla negra ni mensaje de espera).
   - **Showcase en Juego Offline (`0 ms`, Sin Servidor)**: Si colocaste un paquete Offline generado desde la pestaña #7 de **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** en `data/showcase/<system>/<rom>.gif` (`data/showcase_tate/<system>/<rom>.gif` en TATE), `FrontendSync` decodifica y reproduce directamente el `.gif` `RGB888` de 24 bits en local con **`0` llamadas de red**, ¡incluso sin servidor Showcase encendido!
   - **Respaldo en Vivo por Red**: En caso contrario, si **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** está activo en tu red local y **Showcase en Juego** está habilitado, `FrontendSync` solicita la secuencia en una ranura dedicada `{dmd_id}_sync` (enviando tanto el nombre de la ROM / `<setname>` MRA como el título de consola como `fallback_query`, sin alterar las colas de rotación de Showcase), prepara en segundo plano la **Ficha Informativa Animada** + **Panoramas de Carátula/Marquee/Capturas** + **Vídeo de Gameplay** y toma el relevo suavemente cuando está lista.
   - **Ciclo de Reproducción** configurable durante la partida:
     - **Alternar Marquesina y Showcase** *(por defecto)*: alterna entre la secuencia Showcase y una pausa configurable en la marquesina clásica (ej. `45s`).
     - **Reproducir una vez y mantener Marquesina**: reproduce Showcase una vez y mantiene la marquesina fija del juego.
     - **Bucle continuo de Showcase**: repite la presentación Showcase mientras dure la partida.
3. **Al Salir del Juego (`0 ms` y Aborto de Procesos en Servidor)**: Volver al menú de la consola o MiSTer restaura al instante (`0 ms`) las marquesinas del menú y aborta automáticamente cualquier proceso de transcodificación de Showcase en ejecución en el servidor (`1..N` workers por DMD mediante `DELETE /api/v1/clients/{sync_id}/queue`, con cero tráfico HTTP durante la navegación por los menús).
4. **Detalles Específicos de MiSTer FPGA (Cero Desgaste MicroSD, Récords `.nvm` en Vivo y `MiSTer_SAM`)**:
   - Instalación limpia en 1 clic SSH en `/media/fat/Scripts/.arcadematrix/` (con script OSD opcional `Scripts/arcadematrix_sync.sh`), activación quirúrgica de `log_file_entry=1` en `/media/fat/MiSTer.ini` conservando tus ajustes de vídeo/cores, e integración en `/media/fat/linux/user-startup.sh` junto a `tty2oled`, `Zaparoo` o `MiSTer_SAM` (sobrevive a `update_all`).
   - Usa `inotify` sobre `/tmp` en RAM + caché en memoria de directorios y `.mra` (**`0` lecturas repetidas de MicroSD** al desplazarte por el OSD), celebra nuevos récords Top 3 **en directo** en cuanto `Main_MiSTer` guarda `/media/fat/config/nvram/<MRA>.nvm` (o `/media/fat/saves/NEOGEO/*.sav`) al abrir el OSD, admite RetroAchievements con `odelot/Main_MiSTer` (`retroachievements.cfg` en solo lectura + API Web) y rebaja las demos de `MiSTer_SAM` a `"browsing"` (`0` transcodificaciones de vídeo en segundo plano).
5. **Broker MQTT Compartido Automático (Cero Reinstalación y Más RAM Libre)**:
   - Los scripts de consola guardan **únicamente la IP de tu DMD** (`DMD_HOST`) y consultan dinámicamente al DMD qué broker MQTT utilizar.
   - Cuando **Usar Broker MQTT de Showcase si está activo** está habilitado y Showcase está accesible, ArcadeMatrix usa automáticamente el broker MQTT de Showcase y detiene su servicio `mosquitto` local para liberar RAM — volviendo solo al broker local si Showcase se apaga. **¡Nunca tendrás que reinstalar los scripts en Recalbox, Batocera, RetroPie ni MiSTer FPGA!**
6. **Caché Persistente Instantánea y Vaciado en 1 Clic**:
   - Activando la **Caché Persistente de Conversiones On-Demand** en Showcase, los juegos ya convertidos se guardan por `(Sistema + Juego + Resolución + Estilo de Tarjeta)` para arrancar **al instante** en futuras partidas.
   - Pulsa **🗑️ Vaciar Caché de Showcase** directamente desde **Sistema -> MQTT & API -> 🎮 FrontendSync** para limpiar la caché en un clic tras cambiar el diseño de tus tarjetas.

### 🚀 Tutorial de Activación Paso a Paso

#### 1. Instalación Automática en 1 Clic en la Consola (Recomendado)
Ve a **Sistema -> MQTT & API -> 🎮 FrontendSync** en la interfaz Web de ArcadeMatrix, selecciona el SO de tu consola (`Detección auto`, `Recalbox`, `Batocera`, `RetroPie` o `MiSTer FPGA` — SSH por defecto `root` / `1` en MiSTer), introduce la IP y credenciales SSH de la consola y haz clic en **Install Sync Script**.

*(Alternativa manual — descarga **[`ArcadeMatrix-tools.zip`](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip)** sin clonar el repositorio, consulta [tools/README_ES.md](../tools/README_ES.md): ejecuta `ArcadeMatrix-tools/install.sh` / `ArcadeMatrix-tools/install.ps1` desde tu PC/Mac, o copia `ArcadeMatrix-tools/rpi_emulationstation_base_os_setup.sh` a tu consola mediante `scp` e introduce la IP de tu ArcadeMatrix).*

#### 2. Activar Showcase en Juego y Personalizar la Tarjeta
1. En **Sistema -> MQTT & API -> 🎬 DMD Media Showcase**, activa el servidor Showcase y comprueba el indicador **`🟢 Comunicación OK`**.
2. En **🎮 FrontendSync**, pon **Activar MQTT** en **Activado** y habilita **Usar Broker MQTT de Showcase si está activo (libera RAM)** y **Showcase en Juego (Tarjeta + Vídeo Gameplay)**.
3. Elige tu **Ciclo en Juego** (`Alternar Marquesina y Showcase`, `Una vez` o `Bucle continuo`) y el **Estilo de Tarjeta**:
   - **Heredar perfil DMD desde Showcase Studio**: usa el diseño configurado en el Studio de Showcase.
   - **Personalizado en el DMD**: configura el diseño (`Classic Split`, `Badge Header`, `Full Art`, `Minimal`), el tema (`Tinted`, `Neon Border`, `Poster Wash`), la velocidad de sinopsis, panoramas, duración/FPS/encuadre de vídeo y realce de color directamente desde el DMD.
4. Haz clic en **Guardar ajustes MQTT**, ¡lanza cualquier juego en tu consola y disfruta!

### ¿Cómo funciona la arquitectura del daemon?
A diferencia de scripts bloqueantes que se ejecutan con cada movimiento del joystick, ArcadeMatrix instala **un daemon Python/Shell ultraligero (`arcadematrix_daemon.py`) en segundo plano**.
* **Cero lag:** guiado por eventos (`inotify` + caché RAM O(1) de directorios en MiSTer FPGA). EmulationStation y el OSD de MiSTer no sufren stutter ni lag, incluso desplazándose a máxima velocidad.
* **Anti-spam (debounce):** recorrer rápidamente cientos de juegos nunca satura la red; solo las selecciones estables o los lanzamientos de juego (`0 ms` de debounce) se publican por MQTT QoS 1 persistente.
* **Thread safety:** del lado de la matriz LED, las descargas y el motor de dibujo están aislados mediante snapshots atómicos sin bloqueos.
