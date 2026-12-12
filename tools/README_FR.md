🇬🇧 [English](README.md) | 🇫🇷 Français | 🇪🇸 [Español](README_ES.md)

# tools/

Utilitaires côté PC/manuels pour ArcadeMatrix_RPi. Ce sont des outils compagnons autonomes (non compilés dans le daemon Rust) que vous exécutez séparément sur votre ordinateur ou sur votre console rétro (Recalbox / Batocera / RetroPie / MiSTer FPGA).

## Sommaire

- [`mugen_extractor/`](#mugen_extractor)
- [`rpi_emulationstation_base_os_setup.sh` (et `recalbox_setup_mqtt.sh`)](#rpi_emulationstation_base_os_setupsh-et-recalbox_setup_mqttsh)

---

## `mugen_extractor/`

Convertit les fichiers de personnages MUGEN (`.sff`/`.air`) au format binaire de sprite `.fgt`
utilisé à la fois par `src/engines/fighter.rs` de ce projet **et** par le `FighterEngine` (C++) du
projet frère ESP32 - c'est le même outil, conservé identique dans les deux dépôts puisqu'il n'y a
pas de mécanisme de package partagé entre ces deux bases de code indépendantes. Voir
`mugen_extractor/README_FR.md` pour l'utilisation complète.

## `rpi_emulationstation_base_os_setup.sh` (et `recalbox_setup_mqtt.sh`)

Un script shell autonome que vous copiez sur votre console de rétro-gaming (Recalbox, Batocera, RetroPie ou MiSTer FPGA) et exécutez **directement sur
l'appareil via SSH** (pas depuis votre PC) pour installer le daemon MQTT "en cours de lecture" :

1. `ssh <user>@<ip-console>` (ex : `root@<ip>` mot de passe `recalboxroot` pour Recalbox, `root`/`linux` pour Batocera, `pi`/`raspberry` pour RetroPie, `root`/`1` pour MiSTer FPGA).
2. Lancez le script :
   ```bash
   sh /tmp/rpi_emulationstation_base_os_setup.sh
   ```
3. Saisissez l'adresse IP de votre ArcadeMatrix (ESP32 ou Raspberry Pi) lorsque demandée.
4. Sélectionnez votre système cible :
   - `1: Détection automatique`
   - `2: Recalbox`
   - `3: Batocera`
   - `4: RetroPie`
   - `5: MiSTer FPGA`
5. Le script installe automatiquement le daemon, configure le démarrage du système (`/media/fat/MiSTer.ini` + `/media/fat/linux/user-startup.sh` sur MiSTer FPGA) et le démarre en direct immédiatement.

Ce qu'il installe :
- Un petit daemon Python (`arcadematrix_daemon.py` ou hook d'événements EmulationStation) qui surveille la navigation, les lancements et les sorties de jeux (incluant l'OSD MiSTer FPGA `/tmp/*` `.mra`/`.mgl`/cores via `inotify` Linux + cache RAM O(1)) et publie `{"status": "playing"|"browsing"|"stopped", "game": "<nom de base de la rom>", "system": "<SystemId>", "title": "<titre affiché>"}` en MQTT QoS 1 persistant sur `system/playing/<os>` (`system/playing/recalbox`, `system/playing/batocera`, `system/playing/retropie` ou `system/playing/mister`) :
  - `"title"` est optionnel et inclus automatiquement lorsque le titre lisible du jeu sur la console (`Game=` dans `/tmp/es_state.inf` sur Recalbox, `$5` sur Batocera ou `<name>` `.mra` sur MiSTer) diffère de `"game"`, permettant à `dmd_media_showcase` de résoudre les noms courts de ROMs via `fallback_query`.
  - Publier `"browsing"` ou `"stopped"` en quittant un jeu restaure les marquees de menu en `0 ms` et ordonne à `FrontendSync` d'interrompre immédiatement tout processus de conversion Showcase en cours sur le serveur (`DELETE /api/v1/clients/{sync_id}/queue`, avec `0` requête HTTP `DELETE` pendant la simple navigation dans les menus).
- `arcadematrix_companion_sync.py` : compagnon de synchro mono-fichier Python 3 stdlib pur (Recalbox / Batocera / RetroPie / MiSTer FPGA) qui extrait les high scores locaux MAME/FBNeo `.hi`, MiSTer `/media/fat/config/nvram/*.nvm` & Neo-Geo `/media/fat/saves/NEOGEO/*.sav` et NVRAM via un catalogue `hi2txt-xml` embarqué (~3 020 ROMs, passes exacte et tolérante `±1..8 o` + watcher live `st_mtime` pendant l'OSD), ainsi que la progression et les trophées RetroAchievements `[RCHEEVOS]` / `odelot/Main_MiSTer`.
- L'intégration au démarrage assurant la persistance après chaque redémarrage.

**Note pour les utilisateurs qui ont aussi un appareil ESP32 ArcadeMatrix** :
Ce daemon et le format de topic standard (`system/playing/#`) sont 100% identiques et compatibles entre les versions ESP32 et Raspberry Pi. Une seule installation sur votre console sert les deux appareils simultanément. Vous pouvez également exécuter l'installeur automatisé côté PC (`tools/install.sh` / `tools/install.ps1`).

**Normalement cela se fait automatiquement via la fonctionnalité d'installation SSH de l'interface
web** (`src/core/ssh_installer.rs`, déclenchée depuis la page Réglages) - ce script est le recours
manuel pour ceux qui préfèrent ne pas donner leurs identifiants SSH Recalbox à l'application, ou qui
ont besoin d'inspecter/personnaliser exactement ce qui est installé avant de l'exécuter.
