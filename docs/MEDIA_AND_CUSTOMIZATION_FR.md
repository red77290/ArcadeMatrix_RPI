# Gestion des Médias, Interface Web, Installation Avancée & Configuration

🇬🇧 [English](MEDIA_AND_CUSTOMIZATION.md) | 🇫🇷 Français | 🇪🇸 [Español](MEDIA_AND_CUSTOMIZATION_ES.md)

## Sommaire

- [🎨 Gestion des médias](#-gestion-des-médias)
- [🕸️ Interface Web](#-interface-web)
- [📂 Gestion des médias (GIFs et sprites MUGEN)](#-gestion-des-médias-gifs-et-sprites-mugen)
- [🛠️ Installation Avancée](#-installation-avancée)
- [⚙️ Configuration avancée (config.json)](#-configuration-avancée-configjson)

---

## 🎨 Gestion des médias

L'image précompilée inclut une **partition DATA dédiée** formatée en exFAT. Cela signifie que vous pouvez brancher directement votre carte SD sur votre ordinateur Windows ou Mac pour glisser-déposer vos fichiers sans avoir besoin de SSH ni de FTP !

### Sprites & GIFs
* **`/fighters_32/`** ou **`/fighters_64/`** : placez ici vos sprites `.fgt` (voir la section Sprites MUGEN ci-dessous).
* **`/gifs/`** : déposez vos boucles `.gif` dans des dossiers à l'intérieur.
L'interface Web analysera automatiquement ces dossiers et vous permettra de cocher ceux que vous voulez lire !

### Fonts
* **`/fonts/`** : déposez ici vos fichiers `.ttf`, `.otf` ou `.bdf`. 
Par défaut, le projet est livré avec `PressStart2P.ttf`, `VT323.ttf` et `DotGothic16.ttf`.

---

## 🕸️ Interface Web
Naviguez vers `http://<YOUR_PI_IP>:8080/` pour accéder au panneau de contrôle.

L'interface est alignée sur la version ESP32, avec les contrôles du Dashboard, la sélection de Playlist, la configuration de l'horloge, les paramètres Showcase Server et MQTT, ainsi que des contrôles supplémentaires pour les **Gradients** et les **Unlimited Sizes**.

---

## 📂 Gestion des médias (GIFs et sprites MUGEN)

### Ajouter des GIFs
Déposez simplement n'importe quels fichiers `.gif` standards dans le répertoire `gifs/` :
```text
ArcadeMatrix_RPi/
└── gifs/
    ├── mario_run.gif
    ├── sonic_wait.gif
    └── ...
```

### Ajouter des sprites MUGEN
Pour obtenir des performances parfaites à 60fps et des alignements exacts de « virtual ground » sur d'immenses rosters de personnages, le moteur Fighter utilise des fichiers `.fgt` prétraités accompagnés de manifestes `index.json` / `index.txt`.

> 💡 **Packs Prêts à l'Emploi (Sans Python) :** Téléchargez **[⬇️ `fighters_32_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_32_rpi.zip)** (`64×32`, `128×32` & TATE vertical) ou **[⬇️ `fighters_64_rpi.zip`](https://github.com/red77290/ArcadeMatrix-Assets/releases/latest/download/fighters_64_rpi.zip)** (`128×64` & `256×64` HD) et décompressez-les directement à la racine de votre partition **DATA** (`DATA:/fighters_32/` ou `DATA:/fighters_64/`).

**Convertir vos propres personnages MUGEN (ne déposez pas d'images brutes directement !) :**
Téléchargez **[`ArcadeMatrix-tools.zip`](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip)** (sans télécharger le code source complet) et utilisez `mugen_extractor/mugen_extractor.py` (également situé dans `../tools/mugen_extractor/` du dépôt) pour traiter vos personnages MUGEN.

L'extracteur lira les fichiers `.sff` et `.air` de MUGEN, calculera les bounding boxes parfaites pour éviter le jitter des animations, et exportera des fichiers `.fgt` optimisés directement dans vos dossiers `fighters_32/` et `fighters_64/`.

Veuillez consulter `../tools/mugen_extractor/README_FR.md` pour les instructions complètes sur l'ajout de nouveaux personnages MUGEN !

---

## 🛠️ Installation Avancée

### Option 2 : installation manuelle
Si vous préférez l'installer manuellement sur un **Raspberry Pi OS Lite (64-bit)** fraîchement installé :
Une fois connecté à votre Raspberry Pi en SSH :

```bash
curl -sSL https://raw.githubusercontent.com/red77290/ArcadeMatrix_RPI/main/autoInstall.sh | bash
```
*(Si le dépôt est privé, vous devrez d'abord faire le `git clone` manuellement puis exécuter `./autoInstall.sh` depuis le dossier.)*

Le script va automatiquement :
1. Installer Rust, Actix-web, image-rs et `build-essential`.
2. Télécharger et compiler le pilote `hzeller/rpi-rgb-led-matrix`.
3. Configurer `systemd` pour démarrer automatiquement ArcadeMatrix au boot.

### Option 3 : Installation depuis un ordinateur via script (Smart Deploy)
Si vous souhaitez compiler l'application sur votre propre ordinateur (beaucoup plus rapide) et la déployer automatiquement sur le Raspberry Pi, vous pouvez utiliser les scripts de déploiement intelligents basés sur Docker.

**Sur macOS / Linux :**
```bash
bash scripts/deploy.sh --ip <PI_IP> --user <PI_USER> --pass <PI_PASS>
# Exemple : bash scripts/deploy.sh --ip 192.168.1.177 --user pi --pass raspberry
```

**Sur Windows (PowerShell) :**
```powershell
.\scripts\deploy.ps1 -Ip "192.168.1.177" -User "pi" -Pass "raspberry"
```
*Le script détectera automatiquement l'architecture de votre Pi, compilera le binaire via Docker, arrêtera le service distant, enverra le fichier et relancera l'application.*

---

## ⚙️ Configuration avancée (config.json)

Si vous préférez éditer les réglages manuellement au lieu d'utiliser l'interface Web, vous pouvez modifier directement le fichier `config.json` situé sur la partition **DATA** de votre carte SD. C'est particulièrement utile pour configurer le Wi-Fi avant le premier démarrage.

> ℹ️ ArcadeMatrix utilise un unique **`config.json`** structuré (l'ancien format `conf.ini` a été supprimé). Le fichier est **autoréparateur** : toute clé manquante est recréée avec sa valeur par défaut au démarrage, donc une modification partielle à la main reste toujours sûre.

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

Points clés :
* **`matrix`** — pilote matériel (taille du panneau, `mapping`, `rgb_sequence`, `slowdown`, `disable_hardware_pulsing`, ...). Le modifier déclenche un redémarrage automatique.
* **`wifi`** — définissez `configured: false` pour forcer une tentative de (re)connexion au prochain démarrage (remis automatiquement à `true` en cas de succès). Utilisez `disable_internal: true` avec un dongle USB externe.
* **`mqtt`** — synchronisation des marquees Recalbox/Batocera (voir ci-dessous).
* **`system`** — fuseau horaire, langue, format 24h et planning Nuit/Veille (`night_brightness: 0` éteint complètement le panneau).
* **`instances` / `rotation`** — chaque moteur est une *instance* autonome ; `rotation` décide l'ordre d'affichage et le `duration_sec` de chaque créneau. Modifier une instance depuis la Web UI s'applique **à chaud, sans redémarrage**.
* **`api_auth_enabled` / `api_token`** — lorsqu'ils sont activés, les endpoints sensibles exigent l'en-tête `X-API-Token` (voir la note API ci-dessous).

👉 **Référence complète champ par champ :** [docs/CONFIGURATION_FR.md](CONFIGURATION_FR.md).

### 🔒 Authentification API
`api_auth_enabled` vaut `false` par défaut afin que la Web UI intégrée fonctionne immédiatement. Passez-le à `true` (et copiez l'`api_token` généré automatiquement) pour exiger l'en-tête `X-API-Token` sur les endpoints sensibles comme `/api/wifi`, `/api/mqtt/install`, `/api/system/reboot` et `/api/system/shutdown`. Activez-le dès que l'appareil est accessible au-delà d'un LAN de confiance.
