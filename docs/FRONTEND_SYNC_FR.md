# DMD Media Showcase & Intégration Consoles (Recalbox / Batocera / RetroPie)

🇬🇧 [English](FRONTEND_SYNC.md) | 🇫🇷 Français | 🇪🇸 [Español](FRONTEND_SYNC_ES.md)

## Sommaire

- [🎬 Découverte Média Clé en Main — Zéro Config (dmd_media_showcase)](#-découverte-média-clé-en-main--zéro-config-dmd_media_showcase)
- [🕹️ Intégration Recalbox, Batocera & RetroPie (Pixelcade Marquees + Showcase en Jeu + High Scores & RetroAchievements)](#-intégration-recalbox-batocera--retropie-pixelcade-marquees--showcase-en-jeu--high-scores--retroachievements)

---

## 🎬 Découverte Média Clé en Main — Zéro Config ([dmd_media_showcase](https://github.com/red77290/dmd_media_showcase))

Les 4 moteurs Showcase (`retro_games`, `movie_showcase`, `series_showcase`, `anime_showcase`) s'appuient sur l'application compagnon **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** lancée sur une machine du réseau local (PC Windows, Mac, Linux, NAS, Docker ou un autre Raspberry Pi) pour diffuser sans répétition affiches RGB565, panoramas, synopsis traduits (`fr`, `en`, `es`, `de`, `it`) et vidéos à 30 FPS sans aucun fichier à préparer :
1. **0 config — lancez l'exécutable et ça tourne :** téléchargez **[la dernière release](https://github.com/red77290/dmd_media_showcase/releases/latest)** et exécutez directement **`dmd-media-showcase.exe`** (Windows `.zip`), **`DMD Media Showcase.app`** (macOS `.dmg`), `./start_showcase.sh` (Linux) ou le conteneur Docker. Clés API chiffrées et outils sont déjà inclus, et l'application s'annonce automatiquement sur `http://dmdmediashowcase.local:8890`.
2. **Activez le toggle sur le DMD :** dans l'onglet **Settings** de la Web UI d'ArcadeMatrix (`MQTT & API` -> **🎬 DMD Media Showcase**), l'URL `http://dmdmediashowcase.local:8890` est déjà pré-remplie (`showcase.enabled = false` par défaut). Passez **Activer DMD Media Showcase** sur **Activé**, enregistrez, et vérifiez le témoin **`🟢 Communication OK (v3.0.0)`**.
3. **Profitez & explorez l'appli Web si vous le souhaitez :** ajoutez `retro_games`, `movie_showcase`, `series_showcase` ou `anime_showcase` à votre rotation (`display_duration_sec` de `15` à `120` secondes, respecté automatiquement afin que les séquences Poster + Synopsis + Vidéo ne soient jamais coupées prématurément). Pour personnaliser le rendu (Studio de cartes & simulateur LED, tags systèmes/genres/décennies, recherche à la demande, sources) ou suivre le **monitoring** en direct, ouvrez simplement l'application Web sur `http://dmdmediashowcase.local:8890/`.

---

## 🕹️ Intégration Recalbox, Batocera & RetroPie (Pixelcade Marquees + Showcase en Jeu + High Scores & RetroAchievements)

ArcadeMatrix prend en charge les marquees instantanés **style Pixelcade** pendant la navigation dans les menus, la présentation automatique **Showcase en Jeu** (Fiche Info Animée + Panoramas + Vidéo de Gameplay), les **High Scores Arcade (`Hall of Fame`)**, les **cartes de progression RetroAchievements (`RA`)** et les **célébrations 60 FPS avec feux d'artifice et héros (`SyncCelebration`, Priorité 55)** dès que vous débloquez un succès ou battez un record Top 3 sur votre console Recalbox, Batocera ou RetroPie !

> [!IMPORTANT]
> **Version minimale de Batocera requise :** La synchronisation dynamique des marquees pendant la navigation dans les listes de jeux et de systèmes requiert **Batocera v33 ou supérieur** (Batocera a introduit les hooks de script EmulationStation `game-selected` et `system-selected` à partir de la version 33). Sur Batocera v32 et versions antérieures, seuls les événements de lancement et d'arrêt de jeu (`game-start`, `game-end`) sont supportés. Recalbox est intégralement pris en charge sur toutes ses versions grâce à son démon de scrutation d'état natif.

### ✨ Fonctionnement Concret côté Utilisateur
1. **Navigation dans les Menus (`0 ms` — Marquee Instantané)** : Quand vous parcourez vos listes de jeux, le Raspberry Pi télécharge les marquees officielles Pixelcade en arrière-plan, les met en cache sur votre carte SD et les affiche instantanément sur votre matrice LED.
2. **Lancement d'un Jeu (Showcase en Jeu Transparent)** :
   - Dès le lancement d'un jeu, le **marquee classique s'affiche immédiatement** (aucun écran noir ni message d'attente).
   - **Showcase en Jeu Offline (`0 ms`, Sans Serveur)** : Si vous avez déposé un pack Offline Recalbox/Batocera généré depuis l'onglet #7 de **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** dans `data/showcase/<system>/<rom>.gif` (`data/showcase_tate/<system>/<rom>.gif` en TATE), `FrontendSync` décode et lit directement le `.gif` `RGB888` 24 bits en local avec **`0` appel réseau** — même sans serveur Showcase actif !
   - **Repli Serveur Live** : Sinon, si **[dmd_media_showcase](https://github.com/red77290/dmd_media_showcase)** est actif sur votre réseau et que **Showcase en Jeu** est activé, `FrontendSync` demande la séquence sur un slot dédié `{dmd_id}_sync` (en transmettant le nom de la ROM ainsi que le titre console en `fallback_query`, sans perturber les files de rotation Showcase), prépare en tâche de fond la **Fiche Info Animée** + **Panoramas Jaquette/Marquee/Screenshots** + **Vidéo de Gameplay**, et prend la main en douceur dès qu'elle est prête.
   - Choix du **Cycle d'Affichage** pendant la partie :
     - **Alterner Marquee & Showcase** *(par défaut)* : alterne entre la présentation Showcase et une pause configurable sur le marquee classique (ex. `45s`).
     - **Lire une fois puis garder le Marquee** : joue la séquence Showcase une fois, puis laisse le marquee du jeu affiché.
     - **Boucler le Showcase en continu** : répète la séquence Showcase tant que le jeu tourne.
3. **Retour au Menu (`0 ms` & Arrêt des Conversions Serveur)** : Quitter le jeu redonne instantanément (`0 ms`) la main aux marquees de menu et interrompt automatiquement tous les processus de transcodage Showcase en cours côté serveur (`1..N` workers par DMD via `DELETE /api/v1/clients/{sync_id}/queue`, sans aucun trafic HTTP lors de la navigation dans les menus).
4. **Partage Automatique du Broker MQTT (Zéro Réinstallation & Gain de RAM)** :
   - Les scripts installés sur la console ne stockent désormais **que l'adresse IP du DMD** (`DMD_HOST`) et demandent dynamiquement au DMD quel broker MQTT utiliser.
   - Lorsque **Utiliser le Broker MQTT Showcase si actif** est coché et que Showcase est joignable, ArcadeMatrix utilise automatiquement le broker MQTT de Showcase et arrête son service `mosquitto` local pour libérer de la RAM — puis repasse automatiquement sur son broker local si Showcase est éteint. **Aucune réinstallation de script n'est jamais nécessaire sur Recalbox ou Batocera !**
5. **Cache Persistant Instantané & Purge en 1 Clic** :
   - En activant le **Cache Persistant des Conversions On-Demand** sur Showcase, chaque jeu déjà converti est conservé sur disque par `(Système + Jeu + Résolution + Style de Carte)` pour démarrer **instantanément** lors des prochaines parties.
   - Cliquez sur **🗑️ Vider le Cache Showcase** directement dans **Système -> MQTT & API -> 🎮 FrontendSync** pour vider les conversions en un clic après un changement de style de carte.

### 🚀 Tutoriel d'Activation Pas à Pas

#### 1. Installation Automatique en 1 Clic sur la Console (Recommandé)
Allez dans **Système -> MQTT & API -> 🎮 FrontendSync** sur l'interface Web ArcadeMatrix, choisissez l'OS de votre console (`Détection auto`, `Recalbox`, `Batocera` ou `RetroPie`), saisissez l'IP de la console et ses identifiants SSH, puis cliquez sur **Install Sync Script**.

*(Alternative manuelle — téléchargez **[`ArcadeMatrix-tools.zip`](https://github.com/red77290/ArcadeMatrix_RPI/releases/latest/download/ArcadeMatrix-tools.zip)** sans cloner le dépôt, voir [tools/README_FR.md](../tools/README_FR.md) : lancez `ArcadeMatrix-tools/install.sh` / `ArcadeMatrix-tools/install.ps1` depuis votre PC/Mac, ou copiez `ArcadeMatrix-tools/rpi_emulationstation_base_os_setup.sh` sur votre console via `scp` et saisissez l'IP de votre ArcadeMatrix).*

#### 2. Activer le Showcase en Jeu & Personnaliser votre Carte
1. Dans **Système -> MQTT & API -> 🎬 DMD Media Showcase**, activez le serveur Showcase et vérifiez le témoin **`🟢 Communication OK`**.
2. Dans **🎮 FrontendSync**, passez **Activer MQTT** sur **Activé**, puis activez **Utiliser le Broker MQTT Showcase si actif (libère la RAM)** et **Showcase en Jeu (Carte + Vidéo Gameplay)**.
3. Sélectionnez votre **Cycle en Jeu** (`Alterner Marquee & Showcase`, `Une seule fois` ou `Boucle continue`) et votre **Style de Carte** :
   - **Hériter du profil DMD sur Showcase Studio** : utilise le design visuel configuré dans le Studio de Showcase.
   - **Personnalisé sur le DMD** : configurez la mise en page (`Classic Split`, `Badge Header`, `Full Art`, `Minimal`), le thème (`Tinted`, `Neon Border`, `Poster Wash`), la vitesse du synopsis, les panoramas, la durée/FPS/cadrage vidéo et le boost couleurs directement depuis le DMD.
4. Cliquez sur **Enregistrer les paramètres MQTT** — lancez un jeu sur votre console et profitez !

### Comment fonctionne l'architecture du daemon ?
Contrairement aux scripts natifs Recalbox qui s'exécutent (et figent le système) à chaque mouvement de joystick, ArcadeMatrix installe **un daemon Python/Shell ultra-léger (`arcadematrix_daemon.py`) en arrière-plan**.
* **Zéro lag :** consomme 0 % de CPU. EmulationStation ne subit aucun stutter ni lag, même en défilant à vitesse maximale.
* **Anti-spam (debounce) :** si vous parcourez rapidement 50 jeux, le daemon n'inondera pas le réseau. Il n'envoie le message à la matrice que si vous restez sur un jeu plus de 150 millisecondes.
* **Thread safety :** côté matrice LED, les téléchargements et le moteur de dessin sont séparés par des threads avec des verrous robustes, empêchant les gels et la corruption du cache d'images.
