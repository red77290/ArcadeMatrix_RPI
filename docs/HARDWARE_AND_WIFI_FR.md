# Matériel, Interférences Wi-Fi (Lignes VHS) & Points Forts d'Architecture

🇬🇧 [English](HARDWARE_AND_WIFI.md) | 🇫🇷 Français | 🇪🇸 [Español](HARDWARE_AND_WIFI_ES.md)

## Sommaire

- [🚀 Prérequis matériels & Compatibilité](#-prérequis-matériels--compatibilité)
- [⚠️ Avertissement Matériel : Wi-Fi & Interférences (Lignes VHS)](#-avertissement-matériel--wi-fi--interférences-lignes-vhs)
- [🔧 Configuration de la matrice](#-configuration-de-la-matrice)
- [🌟 Points Forts de l'Architecture (Exclusivités RPi & Alignement ESP32)](#-points-forts-de-larchitecture-exclusivités-rpi--alignement-esp32)

---

## 🚀 Prérequis matériels & Compatibilité

Grâce à l'implémentation Rust natif ultra-léger (~5 Mo de binaire, ~10 Mo de RAM, 0% d'utilisation CPU au repos), **ArcadeMatrix prend désormais pleinement en charge les anciennes générations de Raspberry Pi sans aucun ralentissement ni baisse de framerate** :

1. **Raspberry Pi** : 
   - **Anciens modèles / Mono-cœur** : Pi 1 (B, B+, A+), Pi Zero, Pi Zero W *(Pleinement pris en charge avec 0 lag grâce à Rust !)*
   - **Multi-cœurs** : Pi 2, Pi 3, Pi 4, Pi Zero 2 W *(Recommandé)*
   - *(⚠️ **Avertissement Pi 5** : La bibliothèque hzeller rgb-led-matrix ne prend PAS en charge nativement le Pi 5 via GPIO à cause de la nouvelle puce RP1. Vous devez utiliser une carte adaptatrice active pour Pi 5 !).*
2. **Matrice LED RGB** : panneaux HUB75 (ex. 64x64, 128x32, 256x64).
3. **Adafruit RGB Matrix HAT** (ou Joy-IT, ou câblage personnalisé).
4. **Carte MicroSD** (16 Go ou plus recommandés pour l'image précompilée).

---

## ⚠️ Avertissement Matériel : Wi-Fi & Interférences (Lignes VHS)

Les Raspberry Pi (particulièrement les Pi 3 et Zero W) partagent l'horloge de leur bus Wi-Fi interne avec le contrôleur **PWM/PCM** utilisé par la matrice LED.

Lorsque l'on pilote de très grandes matrices (comme du **256x64**), le contrôleur DMA doit pousser une quantité massive de données vers les broches GPIO. Si le pulsing matériel est activé (`disable_hardware_pulsing = false`), cela crée une intense saturation de la bande passante DMA qui **asphyxie la puce Wi-Fi interne (SDIO)**, provoquant de sévères pertes de paquets, du lag, et des déconnexions.

Bien qu'un Wi-Fi instable puisse être tolérable si vous utilisez l'interface Web uniquement pour changer l'horloge de temps en temps, cela casse complètement les fonctionnalités qui dépendent d'une connexion internet ou locale stable :
* **Recalbox/Batocera/Pixelcade (MQTT)** : Perte des messages ou déconnexion du broker.
* **Crypto & Bourse (Stocks)** : Les appels API vont subir des timeouts et échoueront.
* **Météo (Weather)** : Les appels API échoueront.

**Solutions & Sélection du Pipeline de Rendu :**

ArcadeMatrix RPi intègre désormais l'abstraction canonique `IDrawingSurface` avec un sélecteur configurable de **Pipeline de Rendu** dans l'interface Web (`#sys-tab-hardware`) :

1. **`canvas_single` (Recommandé / Par défaut en mode `auto`)** : Canevas hors-écran unique avec présentation par plages de lignes zéro-copie et détection des zones sales `DirtyBounds`. Sur les images fixes d'horloges et les animations calmes, `present()` détecte immédiatement l'état clean et ne sollicite jamais inutilement le bus mémoire Broadcom ni le moteur DMA. Cela **supprime totalement les déconnexions Wi-Fi SDIO et la famine de bus** sur Raspberry Pi !
2. **`canvas_double`** : Double canevas hors-écran avec swap de buffers pour une fluidité sans déchirement maximale lorsque la contention Wi-Fi n'est pas un problème (ex. Ethernet / Wi-Fi USB).
3. **`direct_double`** : Double-buffer matériel direct via le FFI C de `rpi-rgb-led-matrix`.
4. **`direct_single`** : Framebuffer direct matériel unique.
5. **Utiliser un câble Ethernet (RJ45)** (Pi 3B/4) : Contourne complètement la puce Wi-Fi SDIO.
6. **Utiliser un Dongle Wi-Fi USB** : Les contrôleurs USB utilisent un bus interne différent et sont immunisés contre la saturation DMA du PWM.
7. **Mettre `disable_hardware_pulsing = true`** : Force la matrice à utiliser un rendu logiciel (CPU bit-banging) au lieu du DMA matériel. Votre Wi-Fi fonctionnera à la perfection, mais vous verrez un léger effet de "lignes VHS" (scintillement) sur la matrice.

*(Note : Les matrices **128x32** nécessitent 4 fois moins de bande passante DMA, elles fonctionnent donc généralement très bien avec le pulsing matériel activé et le Wi-Fi interne).*

*(Note concernant le **Raspberry Pi 4** : Le Pi 4 utilise une architecture PCIe et un contrôleur DMA beaucoup plus rapides. Il est très probable qu'il ne soit PAS impacté par ce bug de saturation Wi-Fi en 256x64. Cependant, cela n'a pas encore été testé officiellement car nous n'avons pas de Pi 4 sous la main pour le confirmer.)*

### Tableau de Compatibilité Raspberry Pi & Résolution

| Résolution de la matrice | Pipeline de Rendu | Configuration Réseau / Hardware Pulsing | Qualité d'Image | Wi-Fi / APIs / MQTT |
|-------------|-------------------|-----------------------------|----------------|-------------------|
| **Toutes**  | **`canvas_single`** (Défaut) | Wi-Fi Interne + DMA Pulsing | ✅ Parfaite (0 scintillement) | ✅ **100% Stable (Zéro Déconnexion)** |
| **128x32**  | Tout pipeline     | Wi-Fi Interne + `disable_hardware_pulsing = false` | ✅ Parfaite | ✅ Stable |
| **256x64**  | `canvas_double` / `direct` | **Câble Ethernet (RJ45)** + DMA Pulsing | ✅ Parfaite | ✅ Stable |
| **256x64**  | `canvas_double` / `direct` | **Dongle Wi-Fi USB** + DMA Pulsing | ✅ Parfaite | ✅ Stable |
| **256x64**  | `direct_single`   | Wi-Fi Interne + `disable_hardware_pulsing = true` | ⚠️ Léger scintillement | ✅ Stable |
| **256x64**  | `direct_double`   | Wi-Fi Interne + `disable_hardware_pulsing = false` | ✅ Parfaite | ❌ Crash Wi-Fi / Timeouts |

---

## 🔧 Configuration de la matrice
Si vous avez une matrice plus grande que 64x64 ou 128x32, ou si vous utilisez un HAT non Adafruit, vous devrez peut-être ajuster les arguments `hzeller` dans `src/core/matrix.rs`. Par défaut, c'est réglé sur `--led-gpio-mapping=adafruit-hat` et `128x32`.

Vous pouvez aussi modifier la luminosité de la matrice dynamiquement via les paramètres de l'interface Web.
- Activez les modes Standby/Night.

---

## 🌟 Points Forts de l'Architecture (Exclusivités RPi & Alignement ESP32)

* 🎯 **Moteur d'Arbitrage et de Préemption Canonique (`DisplayArbiter`)** : pipeline de décision borné en $O(1)$ zéro-allocation avec arbitrage de priorité (`Rotation` 10 $\to$ `GIF` 20 $\to$ `Marquee` 30 $\to$ `MQTT` 40 $\to$ `InGameShowcase` 45 $\to$ `SyncCelebration` 55), `PreemptionStack<4>`, identité d'intention stricte et nettoyage résilient des sessions orphelines.
* 🧭 **Orientation Réactive & Mode Tate (`OrientationManager`)** : gestion multi-angles manuelle (0°, 90°, 180°, 270°) avec classification automatique du gabarit (`LayoutClass`) et versioning réactif (`DisplayGeometry`).
* 🔄 **Mises à jour Over-The-Air (OTA)** : mettez à jour le binaire Rust directement depuis l'interface Web sans re-flasher votre image de carte SD ! *(Secours / Failsafe : Si une mise à jour OTA casse votre système, branchez votre carte SD sur un PC et déposez un firmware valide nommé `arcadematrix_recovery.bin` à la racine de la partition `bootfs` OU de la partition `DATA`. Il s'installera automatiquement au prochain démarrage !)*
* 🚀 **Performances Rust natives multi-threadées & Gouvernance Mémoire Transparente (`core::memory`)** : moteur multi-threadé hautes performances utilisant Actix-web, réclamation automatique de la mémoire transitoire à chaque transition de moteur (`ManagedEngineWrapper` + `malloc_trim(0)`), garde-fou RSS périodique et pools de clients HTTP partagés bornés.
* ⚡ **Pipeline Canvas Zéro-Copie DirtyBounds (`canvas_single`)** : canevas unique hors-écran avec présentation par tranches de lignes sans copie et suivi de lignes modifiées `DirtyBounds`. Élimine totalement les coupures et interférences Wi-Fi SDIO sur Broadcom !
* 🗂️ **Bibliothèque GIF Réseau & Gestionnaire de Fichiers Web (`/api/gifs/*`)** : gestion complète des playlists GIF directement depuis la Web UI ! Parcourez les dossiers de playlists, téléversez des GIF animés par Wi-Fi/Ethernet, créez/supprimez des dossiers, renommez et réindexez automatiquement en arrière-plan. Support natif double orientation (`?orientation=yoko|tate`) pour affichages horizontaux (Yoko) et verticaux (Tate) — réalisé par [@TooncesToo](https://github.com/TooncesToo) !
* 🔤 **Polices chargeables dynamiquement (`.ttf`)** : déposez n'importe quelle police `.ttf` ou `.otf` directement dans le dossier `fonts/`, et l'interface Web la listera automatiquement pour l'utiliser sur l'horloge ou la date.
* 🌧️ **Véritable pluie numérique Matrix (Katakana)** : un effet Matrix entièrement personnalisé, ultra fluide et authentique (`DotGothic16`) avec des Katakana demi-largeur qui tombent et un texte en espace négatif d'« LED éteintes » qui perce la pluie.
