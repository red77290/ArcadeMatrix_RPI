# ArcadeMatrix RPi 🍓👾

🇬🇧 [English](README.md) | 🇫🇷 Français | 🇪🇸 [Español](README_ES.md)

[![Portail Web Raspberry Pi](https://img.shields.io/badge/Portail%20Web-Images%20SD%20%26%20Guide-00E5FF?style=for-the-badge&logo=raspberrypi&logoColor=black)](https://red77290.github.io/ArcadeMatrix_RPI/)
[![Communauté Telegram](https://img.shields.io/badge/Telegram-Communaut%C3%A9-2CA5E0?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/+DrSdAO8UMUViNmE0)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Soutenir-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

📺 **Démo Vidéo :** https://youtu.be/vAK880Io8yo?si=KSieTymlE7fLyZQs

Implémentation **Rust** d'**ArcadeMatrix** pour **Raspberry Pi** (Pi Zero / 1 / 2 / 3 / 4 / Zero 2 W) pilotant des matrices LED RGB **HUB75** via HAT Adafruit, Joy-IT ou câblage personnalisé à 60 FPS.

> [!IMPORTANT]
> ### 🚀 Première utilisation ? Commencez sur le Portail Web ArcadeMatrix RPi
> Images SD prêtes à flasher, guide illustré et suivi des versions sont réunis au même endroit :
>
> 👉 **[🌐 Ouvrir le Portail Web (`red77290.github.io/ArcadeMatrix_RPI`)](https://red77290.github.io/ArcadeMatrix_RPI/)** — **Images SD & Auto-Installer** · **Guide Débutant** · **Changelog Visuel** · **Stats Flotte**
>
> 👉 **[📖 Lire le Guide de Démarrage Rapide (`docs/QUICKSTART_FR.md`)](docs/QUICKSTART_FR.md)** — Flash MicroSD, lecteur USB `DATA` (Windows/macOS), configuration Wi-Fi, mises à jour OTA et outils compagnons.

---

## Sommaire

- [Démarrage rapide : image précompilée (Recommandé)](#démarrage-rapide--image-précompilée-recommandé)
- [Moteurs intégrés et horloges rétro](#moteurs-intégrés-et-horloges-rétro)
- [Écosystème optionnel](#écosystème-optionnel)
- [Index de la documentation](#index-de-la-documentation)
- [Remerciements, soutien et licence](#remerciements-soutien-et-licence)

---

## Démarrage rapide : image précompilée (Recommandé)

| Pack | Recommandé pour | Télécharger |
| :--- | :--- | :--- |
| **Image 64-bits (`aarch64`)** | Raspberry Pi 3, 4, 5*, Zero 2 W | [⬇️ Télécharger Image 64-bits](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_aarch64.img.xz) |
| **Image 32-bits (`armhf`)** | Raspberry Pi 1, 2, Zero (et tous modèles) | [⬇️ Télécharger Image 32-bits](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix_Release_armhf.img.xz) |
| **Outils Compagnons (`ArcadeMatrix-tools.zip`)** | Sync Recalbox/Batocera/RetroPie, extracteur MUGEN & Home Assistant | [⬇️ Télécharger les Outils](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip) |

> [!NOTE]
> **Carte MicroSD `16 Go` réel minimum (`>= 15,1 Go`) — `32 Go` fortement recommandé.** *(⚠️ Sur Raspberry Pi 5, `rpi-rgb-led-matrix` ne gère pas le GPIO natif RP1 : une carte adaptatrice active Pi 5 est nécessaire — voir [Matériel & Wi-Fi](docs/HARDWARE_AND_WIFI_FR.md)).*

1. **Flashez le fichier `.img.xz` directement** avec **[Raspberry Pi Imager](https://www.raspberrypi.com/software/)** *(répondez **« Non »** aux réglages personnalisés d'OS)* ou **[Balena Etcher](https://etcher.balena.io/)**.
2. **Débranchez puis réinsérez la carte SD** sur votre PC/Mac : un lecteur USB **`DATA`** (exFAT) apparaît *(si Windows propose de formater la partition Linux, cliquez sur **Annuler** — voir [dépannage lecteur `DATA` Windows](docs/QUICKSTART_FR.md))*.
3. **Éditez `config.json`** sur le lecteur **`DATA`** pour indiquer votre Wi-Fi (`ssid` / `password`) et la taille de votre matrice.
4. **Insérez la carte SD dans le Raspberry Pi et allumez-le** : l'IP s'affiche 5 secondes sur la matrice, ouvrez **`http://<IP>:8080`** pour tout piloter (mises à jour OTA incluses).

---

## Moteurs intégrés et horloges rétro

### Aperçu des horloges rétro-gaming

| Metal Slug | Castlevania | Super Mario Bros | Pac-Man |
| :---: | :---: | :---: | :---: |
| ![Metal Slug](docs/assets/clocks/poster_metal_slug.png) | ![Castlevania](docs/assets/clocks/poster_castlevania.png) | ![Super Mario Bros](docs/assets/clocks/poster_super_mario.png) | ![Pac-Man](docs/assets/clocks/poster_pacman.png) |

👉 **[Voir la galerie complète des 10 horloges rétro (`docs/CLOCKS_GALLERY_FR.md`)](docs/CLOCKS_GALLERY_FR.md)**

### Catalogue des moteurs

| Moteur / ID | Simulation Matérielle | Description & Fonctionnalités Clés |
| :--- | :---: | :--- |
| **Desk Master Dashboard**<br>`dashboard` | <img src="docs/assets/engines/engine_dashboard.png" width="240" alt="Moteur Dashboard"> | Horloge de bureau complète avec cadran analogique pixel-art, balayage fluide de trotteuse, horloges mondiales, météo en direct OpenWeatherMap, et bandeau ticker live cryptos Binance & actions Yahoo Finance. |
| **Horloge Rétro Gaming**<br>`clock` | <img src="docs/assets/engines/engine_clock.png" width="240" alt="Horloge Rétro"><br><br>[👉 **Voir la galerie des 10+ horloges rétro ➔**](docs/CLOCKS_GALLERY_FR.md) | Collection exclusive d'horloges animées d'arcade et de consoles rétro (Metal Slug, Castlevania, Mario, Mega Man, Sonic, Pokédex, Pac-Man, Tetris, Horloge Mondiale, Pluie Matrix...) avec sprites 100 % authentiques au pixel près. |
| **Combattants Arcade M.U.G.E.N**<br>`fighter` *(Overlay Transverse)* | <img src="docs/assets/engines/engine_fighter.png" width="240" alt="Moteur Combattants"> | Rendu d'overlay transverse (`system.idle_fighter_enabled`, et non un moteur de rotation autonome) affichant de véritables sprites de jeux de combat rétro (Street Fighter, King of Fighters, etc.) avec barres de vie en temps réel, arènes personnalisées et duels IA au-dessus des horloges et de la date. |
| **Spotify Now Playing**<br>`spotify` | <img src="docs/assets/engines/engine_spotify.png" width="240" alt="Moteur Spotify"> | Affichage en direct du morceau en cours avec pochette d'album en couleur, défilement artiste/titre, mini barres d'égaliseur animées et barre de progression. |
| **Google Cast & Nest**<br>`google_cast` | <img src="docs/assets/engines/engine_googlecast.png" width="240" alt="Moteur Google Cast"> | Découverte automatique mDNS des enceintes Google Home / Nest Audio avec affichage des pochettes, volume et progression de lecture en streaming. |
| **Ticker & Graphique Crypto**<br>`crypto` | <img src="docs/assets/engines/engine_crypto.png" width="240" alt="Moteur Crypto"> | Cotations en direct Binance / CoinGecko, badge de variation sur 24h et courbes sparklines historiques en temps réel avec cache TTL intelligent. |
| **Ticker Bourse & Actions**<br>`stock` | <img src="docs/assets/engines/engine_stock.png" width="240" alt="Moteur Bourse"> | Cotations en temps réel Yahoo Finance, badges de variation 1D % et graphiques d'aires sparkline intrajournaliers pour actions et ETF NASDAQ/S&P. |
| **Météo Dynamique**<br>`weather` | <img src="docs/assets/engines/engine_weather.png" width="240" alt="Moteur Météo"> | Conditions extérieures en direct, températures max/min, humidité, vent et icônes rétro animées via OpenWeatherMap & Open-Meteo. |
| **HUD Télémétrie Système**<br>`system_info` | <img src="docs/assets/engines/engine_sysinfo.png" width="240" alt="Moteur SysInfo"> | Moniteur double colonne en temps réel de l'utilisation CPU (%), RAM (%), température matérielle du SoC Raspberry Pi (°C/°F) et Uptime avec jauges colorées. |
| **Ticker Actualités en Direct**<br>`gnews` | <img src="docs/assets/engines/engine_gnews.png" width="240" alt="Moteur GNews"> | Derniers grands titres en temps réel avec badges de catégories (`[TECH]`, `[MONDE]`, `[ÉCO]`), balise clignotante de direct et bandeau défilant fluide à 60 FPS. |
| **Home Assistant & MQTT**<br>`mqttdata` | <img src="docs/assets/engines/engine_mqttdata.png" width="240" alt="Moteur MQTT Data"> | Tableaux de bord Home Assistant, valeurs de capteurs, graphiques historiques sur 24h et météo locale diffusés via MQTT avec blueprints prêts à l'emploi. |
| **Retro Games Showcase**<br>`retro_games` | <img src="docs/assets/engines/engine_retrogames.png" width="240" alt="Moteur Retro Games Showcase"> | Diffuse des jaquettes de consoles et bornes d'arcade rétro, badges de systèmes, synopsis traduits et vidéos de gameplay RGB565 à 30 FPS.<br>✨ **Via l'app compagnon [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** sur le réseau local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, lancez et ça tourne). |
| **Movie Showcase**<br>`movie_showcase` | <img src="docs/assets/engines/engine_movieshowcase.png" width="240" alt="Moteur Movie Showcase"> | Vitrine cinéma diffusant les affiches de films TMDB/TVDB, notes, synopsis traduits et bandes-annonces vidéo RGB565 à 30 FPS.<br>✨ **Via l'app compagnon [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** sur le réseau local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, lancez et ça tourne). |
| **Series Showcase**<br>`series_showcase` | <img src="docs/assets/engines/engine_seriesshowcase.png" width="240" alt="Moteur Series Showcase"> | Vitrine séries TV affichant les affiches de séries, années de sortie, notes étoiles, synopsis traduits et bandes-annonces RGB565 à 30 FPS.<br>✨ **Via l'app compagnon [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** sur le réseau local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, lancez et ça tourne). |
| **Anime Showcase**<br>`anime_showcase` | <img src="docs/assets/engines/engine_animeshowcase.png" width="240" alt="Moteur Anime Showcase"> | Vitrine anime et manga propulsée par AniList/Jikan/Kitsu avec couvertures, synopsis traduits et extraits vidéo RGB565 à 30 FPS.<br>✨ **Via l'app compagnon [dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** sur le réseau local (`.exe` Windows / `.dmg` macOS / Linux / Docker — **0 config**, lancez et ça tourne). |
| **Lecteur GIF Animés**<br>`gifs` | <img src="docs/assets/engines/engine_gif.png" width="240" alt="Moteur GIF"> | Lecture fluide à 60 FPS d'animations rétro et de playlists locales ou réseau avec accélération de présentation par tranches de lignes zéro-copie. |
| **Bandeau Défilant Marquee**<br>`message` | <img src="docs/assets/engines/engine_message.png" width="240" alt="Moteur Message"> | Enseignes matricielles personnalisables avec typographie ambrée lumineuse, multiples directions de défilement et déclencheurs API REST. |
| **Marquee Borne d'Arcade**<br>`marquee` | <img src="docs/assets/engines/engine_marquee.png" width="240" alt="Moteur Marquee"> | Affichage des marquees de jeux d'arcade officiels via intégration Pixelcade pour configurations Batocera, Recalbox et RetroPie. |
| **Calendrier & Date**<br>`date` | <img src="docs/assets/engines/engine_date.png" width="240" alt="Moteur Date"> | Grande date au style arcade avec ombres portées 3D Capcom/Nintendo, support multilingue (FR, EN, ES) et synchronisation NTP. |
| **Agenda Intelligent (iCal / .ics)**<br>`agenda` | <img src="docs/assets/engines/engine_agenda.png" width="240" alt="Moteur Agenda"> | Synchronisation double calendrier RFC 5545 `.ics` / `webcal://` (Google, Apple iCloud, Outlook, Nextcloud) avec cache binaire persistant sur carte SD (`agenda_<id>.bin`), icônes pixel-art contextuelles, alertes imminentes et mode chill `FREE PLAY` avec Metool endormi. |
| **High Scores & RetroAchievements**<br>`sync_celebration` | <img src="docs/assets/engines/engine_sync_celebration.png" width="240" alt="Moteur Sync Celebration"> | Podiums de records d'arcade `Hall of Fame`, barres d'XP `RetroAchievements` style RPG et célébrations préemptives à 60 FPS (`Priorité 55`) avec feux d'artifice `Q8.8` et caméo de héros lors d'un trophée débloqué ou d'un record Top 3 sur Recalbox, Batocera ou RetroPie. |
| **Enseigne Arcade Vintage (`VSG1`)**<br>`sign` | **Vectoriel 60 FPS & Néon/Fibre 3D** | Moteur vectoriel temps réel `VSG1` bi-mode (rotation multi-instances + studio dédié `🪧 Enseignes` en préemption DMD priorité maximale `Priorité 95`) reproduisant les enseignes mythiques de salles d'arcade et d'éditeurs (Sega, Nintendo, Mikado, Taito, Cave, Capcom, SNK, PlayStation, Xbox...) avec extrusion 3D monolithique (`spin360`, `gimbal`, `cube4`), roues dichroïques à fibres optiques, néon gaz à starter ballast et synchro catalogue GitHub en 1 clic.<br>✨ **Créez et exportez vos propres enseignes `.vsg` sur [ArcadeMatrix Sign Studio](https://red77290.github.io/arcadematrix_sign_studio/)**. |

> [!NOTE]
> **Avertissement sur le rendu matériel :** Les captures d'écran, visuels d'aperçu des moteurs et posters d'horloges présentés dans cette documentation sont des simulations logicielles haute fidélité destinées à illustrer la mise en page, les animations et la disposition des éléments. Le rendu visuel réel sur un panneau LED HUB75 physique peut légèrement différer selon le pas de masque (pitch), le filtre diffuseur acrylique, la luminosité des LEDs et l'éclairage ambiant.

---

## Écosystème optionnel

- **🪧 [ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)** : studio web de création d'enseignes vectorielles SVG → `VSG1` et simulateur de physique lumineuse 60 FPS ([ouvrir le studio en ligne](https://red77290.github.io/arcadematrix_sign_studio/)) avec synchronisation directe en 1 clic sur Raspberry Pi, ESP32 et ESP32-S3.
- **🎬 [DMD Media Showcase](https://github.com/red77290/dmd_media_showcase)** : application compagnon zéro-config (`.exe`, `.dmg`, Linux, Docker) pour diffuser en direct (ou exporter sur SD en mode offline) jeux rétro, films, séries et animes sans répétition.
- **🕹️ Recalbox, Batocera (`v33+`) & RetroPie** : marquees Pixelcade instantanés (`0 ms`), Showcase en jeu (en ligne ou hors-ligne), High Scores et célébrations RetroAchievements installables en 1 clic depuis la Web UI — **[Guide complet (`docs/FRONTEND_SYNC_FR.md`)](docs/FRONTEND_SYNC_FR.md)**.
- **🏠 Home Assistant** : affichage de capteurs, courbes 24h et météo via MQTT avec blueprints prêts à l'emploi — **[Guide Home Assistant (`docs/HOME_ASSISTANT_FR.md`)](docs/HOME_ASSISTANT_FR.md)**.

---

## Index de la documentation

| Ce que vous cherchez | Documentation |
| :--- | :--- |
| **Flasher la carte SD, configurer le Wi-Fi et démarrer** | [Guide de Démarrage Rapide (`docs/QUICKSTART_FR.md`)](docs/QUICKSTART_FR.md) · [Portail Web RPi](https://red77290.github.io/ArcadeMatrix_RPI/) |
| **Voir les 10 horloges rétro thématiques** | [Galerie des Horloges (`docs/CLOCKS_GALLERY_FR.md`)](docs/CLOCKS_GALLERY_FR.md) |
| **Ajouter des GIFs, sprites MUGEN, polices `.ttf`, installation manuelle / Docker Deploy** | [Médias, Web UI & Installation Avancée (`docs/MEDIA_AND_CUSTOMIZATION_FR.md`)](docs/MEDIA_AND_CUSTOMIZATION_FR.md) · [Outils (`tools/README_FR.md`)](tools/README_FR.md) |
| **Relier Recalbox / Batocera / RetroPie et DMD Media Showcase** | [Showcase & Intégration Consoles (`docs/FRONTEND_SYNC_FR.md`)](docs/FRONTEND_SYNC_FR.md) |
| **Connecter Home Assistant (MQTT & blueprints)** | [Guide Home Assistant (`docs/HOME_ASSISTANT_FR.md`)](docs/HOME_ASSISTANT_FR.md) · [Contrat MQTT (`docs/MQTT_DATA_CONTRACT_FR.md`)](docs/MQTT_DATA_CONTRACT_FR.md) |
| **Compatibilité Raspberry Pi (Pi 1 à Pi 5), Wi-Fi / lignes VHS, pipelines & secours OTA** | [Matériel, Wi-Fi & Architecture (`docs/HARDWARE_AND_WIFI_FR.md`)](docs/HARDWARE_AND_WIFI_FR.md) |
| **Référence complète de `config.json` & authentification API** | [Guide de Configuration (`docs/CONFIGURATION_FR.md`)](docs/CONFIGURATION_FR.md) |
| **Compiler en Rust, workspace dev et scripts de déploiement** | [Premiers Pas Dev (`docs/GETTING_STARTED_FR.md`)](docs/GETTING_STARTED_FR.md) · [Scripts (`docs/SCRIPTS_FR.md`)](docs/SCRIPTS_FR.md) |
| **Architecture Rust, parité ESP32, API OpenAPI, ADR et contribuer** | [Architecture (`docs/ARCHITECTURE_FR.md`)](docs/ARCHITECTURE_FR.md) · [Parité ESP32 (`docs/ARCHITECTURE_PARITY_FR.md`)](docs/ARCHITECTURE_PARITY_FR.md) · [Guide Dev (`docs/DEVELOPER_FR.md`)](docs/DEVELOPER_FR.md) · [OpenAPI (`docs/openapi.yaml`)](docs/openapi.yaml) · [Contribuer (`CONTRIBUTING_FR.md`)](CONTRIBUTING_FR.md) |

---

## Remerciements, soutien et licence

### Remerciements

Un immense merci à la communauté open source et aux créateurs des formidables bibliothèques qui font tourner ce projet :
- **[rpi-rgb-led-matrix](https://github.com/hzeller/rpi-rgb-led-matrix)** par hzeller (et les bindings Rust par AidanWallace)
- **[Actix-web](https://github.com/actix/actix-web)** pour l'API web ultra rapide
- **[image-rs](https://github.com/image-rs/image)** pour le traitement d'images
- **[rumqttc](https://github.com/bytebeamio/rumqtt)** pour le support MQTT
- **[@TooncesToo](https://github.com/TooncesToo)** pour le développement de l'API bibliothèque GIF réseau, du téléversement multi-fichiers et du gestionnaire de fichiers Web UI avec support double orientation sur Raspberry Pi et ESP32.
- Et toute la communauté Rust pour avoir créé un écosystème aussi exceptionnel (Tokio, Serde, reqwest, tracing, etc.) !

Un grand merci à la **RPiTeam** pour le super pack de 600 GIFs !

### Soutenir le projet

[![Ko-fi](https://img.shields.io/badge/Ko--fi-M'offrir%20un%20caf%C3%A9-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/red1l)

Si vous appréciez ce projet et souhaitez apporter votre soutien, vous pouvez [m'offrir un café sur Ko-fi](https://ko-fi.com/red1l). C'est entièrement volontaire, sans condition ni rien attendre en retour — simplement un geste sympa qui fait plaisir et aide aux tests sur du nouveau matériel !

### Licence
Ce projet est publié sous la **[Licence MIT](LICENSE)**.

**En résumé :** vous êtes libre d'utiliser, modifier, distribuer et sous-licencier ce logiciel à toute fin, personnelle ou commerciale, à la seule condition de conserver la mention de copyright et la notice de licence d'origine. Consultez le fichier [LICENSE](LICENSE) complet pour plus de détails.
