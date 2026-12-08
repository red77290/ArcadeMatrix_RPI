# Architecture & Guide Développeur — MUGEN Sprite Extractor

🇬🇧 [English](ARCHITECTURE.md) | 🇫🇷 Français | 🇪🇸 [Español](ARCHITECTURE_ES.md) | 📖 [Guide Utilisateur](README_FR.md)

Ce document détaille l'architecture logicielle, le fonctionnement interne des parsers, les spécifications des formats de fichiers et les pistes d'amélioration pour le script `tools/mugen_extractor/mugen_extractor.py`.

---

## Sommaire

- [1. Objectif & Vue d'ensemble](#1-objectif--vue-densemble)
- [2. Pipeline de Traitement Global](#2-pipeline-de-traitement-global)
- [3. Spécifications des Formats MUGEN Décodés](#3-spécifications-des-formats-mugen-décodés)
- [4. Spécification du Format Binaire `.fgt` (ArcadeMatrix Fighter Format)](#4-spécification-du-format-binaire-fgt-arcadematrix-fighter-format)
- [5. Algorithme de Résolution des Palettes (`resolve_master_palette`)](#5-algorithme-de-résolution-des-palettes-resolve_master_palette)
- [6. Guide pour les Développeurs : Comment Contribuer](#6-guide-pour-les-développeurs--comment-contribuer)
- [7. Commandes de Validation & Tests](#7-commandes-de-validation--tests)

---

## 1. Objectif & Vue d'ensemble

Le script **`mugen_extractor.py`** a pour mission de convertir des personnages conçus pour le moteur de jeu de combat **Elecbyte M.U.G.E.N** en animations binaires optimisées (`.fgt` / `.fgt.gz`) pour les moteurs de combat d'**ArcadeMatrix** (ESP32 C++ et Raspberry Pi Rust/Python).

### Défis techniques résolus :
1. **Hétérogénéité des formats MUGEN :** Formats propriétaires binaires (`.sff` v1), scripts d'animation (`.air`), scripts d'états (`.cns` / `.st`) et palettes indexées (`.act`).
2. **Harmonisation des palettes :** Les auteurs MUGEN ont souvent exporté des sprites avec des palettes internes corrompues ou "dummy", s'appuyant sur le remapping dynamique du moteur MUGEN via les fichiers `.act`.
3. **Alignement spatial inter-animations (Virtual Ground) :** Empêcher le personnage de "sautiller" ou de changer de centre de gravité entre une posture d'attente, une marche ou un coup de pied sauté.
4. **Contraintes mémoires embarquées :** Rendre les sprites légers et pré-calculés en format RGB565 natif avec canal de transparence direct.

---

## 2. Pipeline de Traitement Global

```
                     +----------------------------------+
                     | Dossier du Personnage MUGEN      |
                     +----------------------------------+
                                       |
                   +-------------------+-------------------+
                   |                   |                   |
                   v                   v                   v
            [ DefParser ]       [ CnsParser ]       [ SFFv1Parser ]
                   |                   |                   |
     - Trouve sprite/anim/cns   - [Size] (head, scale) - Décode subheaders
     - Résout pal.defaults      - [Statedef] anims     - Cache PCX data
                   |                   |                   |
                   +-------------------+-------------------+
                                       |
                                       v
                                [ AirParser ]
                   - Actions & Frames ([Begin Action])
                   - Offsets relatifs (ox, oy)
                   - Flips graphiques (H, V, HV)
                                       |
                                       v
                         [ resolve_master_palette() ]
                   - Décodage inverse .act Elecbyte (255 - i)
                   - Chaînage SFFv1 initial_palette (same_pal)
                   - Hiérarchie 1P canonique & pal.defaults
                   - Garde anti-effondrement & anti-monochrome
                                       |
                   +-------------------+-------------------+
                   |                                       |
                   v                                       v
            [ Passe 1 : Géométrie ]                [ Passe 2 : Rendu ]
     - Bounding Box globale (orig_w, orig_h) - Application palette maître
     - Calcul ground_y, origin_x, head_y     - Redimensionnement Nearest
     - Calcul de l'échelle (scale)           - Encodage RGB565 binaire (.fgt)
```

---

## 3. Spécifications des Formats MUGEN Décodés

### 3.1. Fichier de Définition (`.def`) — `DefParser`
Le fichier `.def` est le point d'entrée du personnage. Il déclare les associations de fichiers :

* **`[Info]` :**
  * `pal.defaults = 1, 2, ...` : Ordre officiel de préférence des palettes choisi par l'auteur.
* **`[Files]` :**
  * `sprite = <nom>.sff` : Fichier de sprites officiel.
  * `anim = <nom>.air` : Fichier d'animations officiel.
  * `cns = <nom>.cns`, `st = <nom>.cns`, `st1..st10 = ...` : Scripts de constantes et d'états.
  * `pal1` à `pal12 = <nom>.act` : Mapping des 12 palettes de couleurs.

### 3.2. Fichier d'États et Constantes (`.cns` / `.st`) — `CnsParser`
Le parser analyse deux éléments clés :
1. **`[Size]` :**
   * `head.pos = X, Y` : Coordonnée Y de la tête relative au sol (valeur négative, ex: `-90`).
   * `xscale`, `yscale` : Facteurs d'échelle officiels (ex: `0.5` pour les sprites Hi-Res, `2.0` pour les sprites rétro).
2. **`[Statedef <ID>]` :**
   * MUGEN standardise les identifiants d'états :
     * `0` : Stand
     * `20`, `21` : Walk Forward / Walk Back
     * `200..999` : Attaques normales
     * `5000..5020` : Réaction aux coups (Hit)
     * `5030..5150` : Chutes / K.O. (Fall)
     * `180..199` : Victoire (Win) / Provocation (Taunt)
     * `1000..2999` : Attaques spéciales
     * `3000..4999` : Attaques supers
   * `CnsParser` extrait la ligne `anim = <ID>` ou `[State ..., ...] type = ChangeAnim` $\rightarrow$ `value = <ID>`.

### 3.3. Fichier de Sprites SFFv1 (`.sff`) — `SFFv1Parser`
* **Header global (512 octets) :**
  * `signature` : `ElecbyteSpr\0` (12 octets)
  * `num_images` (uint32 à l'offset 20)
  * `first_offset` (uint32 à l'offset 24)
* **Subheader par image (32 octets) :**
  * `next_offset` (uint32, 4o)
  * `data_length` (uint32, 4o)
  * `x`, `y` (int16, 4o) : Axe d'alignement du sprite par rapport au point d'origine
  * `group`, `image` (uint16, 4o) : Clé d'identification du sprite `(grp, img)`
  * `prev_copy` (uint16, 2o)
  * `same_pal` (uint8, 1o)
* **Données PCX :**
  * Image encodée en 8-bit RLE PCX.
  * Les 768 derniers octets contiennent la palette locale VGA 256 couleurs (si `data_length > 768`).

### 3.4. Fichier d'Animations AIR (`.air`) — `AirParser`
Chaque bloc commence par `[Begin Action <ID>]`. Chaque ligne de frame suit le format standard Elecbyte :
```text
grp, img, ox, oy, delay, [flip], [blend]
```
* `ox`, `oy` : Décalages relatifs en pixels ajoutés à l'axe du sprite (`total_ox = sff_x - air_ox`).
* `delay` : Durée d'affichage en ticks (1 tick = 1/60e de seconde, `-1` = boucle infinie).
* `flip` : Flags de retournement (`H` pour horizontal, `V` pour vertical, `HV` pour les deux).
* `blend` : Mode de transparence (`A` = Additif, `S` = Soustractif).

---

## 4. Spécification du Format Binaire `.fgt` (ArcadeMatrix Fighter Format)

Le format `.fgt` est un format d'animation compact et streamable conçu pour minimiser le coût CPU et mémoire sur microcontrôleur :

### Structure du fichier binaire :

| Offset | Taille | Type | Description |
|---|---|---|---|
| `0x00` | 3 octets | ASCII | Magic Bytes : `FGT` |
| `0x03` | 1 octet | uint8 | Version du format (`1`) |
| `0x04` | 2 octets | uint16 LE | Largeur du Canvas (`canvas_w`) |
| `0x06` | 2 octets | uint16 LE | Hauteur du Canvas (`canvas_h`) |
| `0x08` | 2 octets | uint16 LE | Nombre de frames (`num_frames`) |
| `0x0A` | 2 octets | uint16 LE | Couleur de transparence RGB565 (`0x0000`) |
| `0x0C` | `2 * num_frames` | uint16 LE[] | Tableau des délais de chaque frame (en ticks) |
| `0x0C + (2*N)` | `N * W * H * 2` | uint16 LE[] | Flux continu des pixels RGB565 pour chaque frame |

> **Note sur la compression :** L'option `--compress` génère des fichiers `.fgt.gz` via gzip standard, particulièrement adaptés au stockage sur Raspberry Pi ou cartes SD.

---

## 5. Algorithme de Résolution des Palettes (`resolve_master_palette`)

Pour garantir un rendu 1P authentique et éliminer les silhouettes fluorescentes ou monochromes sur tous les personnages MUGEN (rips arcade, captures digitalisées et créations originales) :

1. **Décodage Inverse `.act` Elecbyte (`decode_mugen_act`) & Chaînage Partagé SFFv1 :**
   * Dans la spécification officielle MUGEN `SFFv1`, les fichiers `.act` externes (768 octets = 256 triplets RGB) sont stockés en **ordre d'index inversé** : l'entrée `i` du fichier `.act` correspond à l'index de palette `255 - i` du sprite (l'index `0` étant toujours transparent).
   * Dans `SFFv1Parser`, lorsque le sprite de garde `(0,0)` possède `same_pal != 0` (palette partagée sans marqueur `0x0C` local), il hérite de l'`initial_palette` du Sprite `#0`, et les frames liées (`data_length == 0`) réutilisent `sprite_list[prev]`.

2. **Échantillonnage Multi-Poses du Corps & Hiérarchie 1P Canonique :**
   * Échantillonne les indices de pixels sur la posture `(0,0)` ainsi que sur les poses `walk`/`attack`, en excluant le groupe `9000` (portraits).
   * Classe les candidats par autorité 1P (les rares `.act` non-standards en ordre direct restant uniquement en dernier recours) :
     * **1. Noms 1P explicites dans le DEF (`Normal.act`, `Default.act`, `Classic.act`, `Original.act`) :** **+220 pts**
     * **2. Consensus `DEF(pal1) == SFF(stand)`** (quand `pal.defaults` a été modifié vers un slot alternatif élevé) : **+215 pts**
     * **3. Convention Capcom 6 boutons LP (`pal4 = *01.act` quand `pal1 = *04.act`) :** **+210 pts**
     * **4. Slot principal `DEF(pal.defaults[0])` :** **+200 pts** (`pal.defaults` secondaires : **+150 pts**)
     * **5. Palette SFF Canonique (`sff.stand_palette`) :** **+196 pts**
     * **6. Autres slots DEF / fichiers `.act` du dossier / replis SFF :** **+65..+130 pts**

3. **Validation Structurelle & Perceptuelle (`score_palette`, `[0..32]` pts ou `-9999`) :**
   * **Filtre Anti-RLE (`is_rle_garbage`) :** Rejette les flux de pixels PCX compressés pris à tort pour une palette.
   * **Garde Anti-Effondrement d'Index :** Rejette toute palette où $\ge 4$ indices distincts du sprite s'effondrent sur `(0,0,0)` (`> 32 %` de noir) ou sur un unique triplet de remplissage identique (`> 40 %` des pixels), tout en préservant les tenues volontairement sombres utilisant 1 à 2 indices noirs.
   * **Garde Anti-Masque Chroma & Anti-Dégradé Monochrome Toutes Teintes :** Rejette les fuites de fond chroma (`> 3 %` magenta/vert/cyan purs) et les dégradés d'effets néon à teinte unique sans pénaliser les costumes 1P chauds Rouge/Orange + Peau naturelle.
   * **Filtrage des Helpers Déportés & Cut-Ins Plein Écran :** La sélection de `special1..3` et `super1..3` écarte les projectiles purement additifs (`blend = A/S`), les helpers invisibles `1x1` et les écrans de super plein écran `320x240` / `640x480`.


---

## 6. Guide pour les Développeurs : Comment Contribuer

### 6.1. Ajouter le support du format SFFv2 (MUGEN 1.0 / 1.1)
Le format SFFv2 utilise une structure différente basée sur des blocs LZO, RLE8 ou PNG compressés :
* Implémenter une classe `SFFv2Parser`.
* Détecter la signature dans le header : `ElecbyteSpr\x00` avec version `0x02, 0x00, 0x00, 0x02`.
* Décompresser les sous-blocs LZO / Zlib vers le même dictionnaire d'images en mémoire `self.images[(grp, img)] = {'x': x, 'y': y, 'data': raw_rgba_or_indexed}`.

### 6.2. Supporter l'Alpha Blending (`A`, `S`, `ASxxxDxxx`)
Actuellement, les pixels avec alpha < 128 sont écrits comme transparents (`0x0000`).
* Dans la passe de rendu (`Pass 2`), lire le flag `fr.get('blend')`.
* Pour un mode additif (`A`), convertir les pixels semi-transparents avec un masque spécifique ou pré-mélanger avec un fond sombre.

### 6.3. Ajouter un Mode Palette Hybride (FX / Projectiles séparés)
Si un projectile ou une flamme utilise une palette distincte du corps du combattant :
* Calculer le `score_palette` de la palette locale du PCX pour cette frame spécifique.
* Si le score local est élevé (> 30.0) et correspond à un groupe FX (1000+), utiliser la palette locale au lieu de la `master_palette`.

---

## 7. Commandes de Validation & Tests

Pour tester vos modifications sur un ensemble de personnages de référence :

```bash
# Test interactif guidé
./start_extractor.sh

# Test direct en ligne de commande
python3 mugen_extractor.py --src "/chemin/vers/chars" --dest "./test_out" --mode SCALED --workers 4
```
