🇬🇧 [English](0006-vsg1-vector-sign-engine.md) | 🇫🇷 Français | 🇪🇸 [Español](0006-vsg1-vector-sign-engine_ES.md)

# ADR-0006 : Moteur Vectoriel Temps Réel d'Enseignes Arcade `VSG1` Bi-Mode & Studio de Préemption DMD Direct

## Table des matières

- [Statut](#statut)
- [Contexte](#contexte)
- [Décision](#décision)
- [Conséquences](#conséquences)

---

## Statut
Accepté

## Contexte
Les enseignes lumineuses historiques de salles d'arcade et d'éditeurs (Sega, Nintendo, Game Center Mikado Takadanobaba, Taito, Cave, Capcom, SNK Neo-Geo, Namco, Konami, PlayStation, Xbox) reposent sur des phénomènes optiques physiques — roues chromatiques dichroïques motorisées à fibres optiques, tubes néon gaz à starter ballast, blocs acryliques extrudés en 3D monolithique et cubes rotatifs 4 faces d'Akihabara — impossibles à restituer proprement sur toutes les résolutions HUB75 (`64×32` jusqu'à `256×64`+ en YOKO et TATE) via de simples bitmaps ou GIFs pré-calculés.

Sur Raspberry Pi (`ArcadeMatrix_RPI`), l'architecture impose trois exigences strictes :
1. **Parité Temps Réel `V1.6-FinalLocked` sur le thread H-Core** : `0` allocation mémoire sur le tas (`TrackingAllocator == 0`), `0` verrou mutex sur `matrix-render` (snapshots atomiques `ArcSwap` exclusivement) et préservation des `DirtyBounds` pour protéger le débit Wi-Fi SDIO Broadcom `brcmfmac`.
2. **Séparation Moteur / Renderer (ADR-0004)** : Orchestration d'état isolée dans `src/engines/sign.rs` (`SignEngine`) et rastérisation vectorielle / physique lumineuse pure sans logique métier dans `src/engines/renderers/sign_vector.rs`.
3. **Double Mode d'Exploitation** : Moteur de rotation multi-instances (`engine_id = "sign"`) ET page dédiée `🪧 Enseignes` pilotant directement le panneau LED HUB75 en préemption priorité maximale (`DisplaySourceId::SignPreempt = 95`).

## Décision
1. **Adoption du Bytecode Vectoriel Binaire `VSG1` en Virgule Fixe (`Q12.4` + CRC-32 IEEE 802.3)** :
   - Les enseignes créées dans **[ArcadeMatrix Sign Studio](https://github.com/red77290/arcadematrix_sign_studio)** (`https://red77290.github.io/arcadematrix_sign_studio/`) compilent des tracés SVG normalisés en paquets binaires `VSG1` déterministes (en-tête de `32 octets` + `CRC-32` + polygones pré-triangulés `Q12.4`, polylignes néon et émetteurs fibre optique).
   - Les `42` enseignes officielles (`65,8 Ko`) sont embarquées dans `src/engines/builtin_signs.rs` et surchargeables à chaud par tout fichier `signs/*.vsg` local ou synchronisé depuis GitHub.

2. **Renderer Vectoriel & Physique Lumineuse Zéro-Allocation (`src/engines/renderers/sign_vector.rs`)** :
   - `VsgFrameWorkspace` pré-alloue l'ensemble des buffers scanline, RGB565 et champ de distance de Chamfer une seule fois lors d'un changement de géométrie (jusqu'à `512×512`), garantissant `0` allocation dynamique pendant `render_vsg_vector_frame()` (prouvé sur 500 frames par `TrackingAllocator` dans `tests/test_v16_final_locked.rs`).
   - Implémente l'extrusion 3D solide monolithique sans effet mille-feuille (`spin360`, `gimbal`), le cube 4 faces `cube4` compensé pour les ratios larges `4:1` (`128×32`, `256×64`), le halo néon gaz Chamfer 2 passes, le micro-scintillement 37 Hz, l'allumage starter ballast, la roue fibre optique dichroïque, le reflet métallique CPS et le bloom LED SMD 4-voisins.

3. **Architecture Bi-Mode (`sign` en Rotation + `DisplaySourceId::SignPreempt = 95` en Direct)** :
   - `SignEngine` expose `"sign"` dans `#[distributed_slice(ENGINES)]` avec `15` champs `ConfigField` (`options_endpoint = Some("/api/signs")`) pour la rotation multi-instances.
   - `SignPreemptController` publie sans verrou un `ArcSwap<SignLiveSnapshot>` lu à 60 FPS par l'instance interne `"sign_preempt"` dès que `DisplaySourceId::SignPreempt` (`priorité 95`, `Persistent`, `preemptive = true`) prend la main dans `DisplayArbiter`.
   - Neuf routes Actix-Web (`src/api/signs.rs`) réutilisent le singleton `crate::core::memory::api_http_client()` pour la synchronisation GitHub `_catalog/signs.tsv`, l'import `.vsg` et le pilotage temps réel.

## Conséquences
- **Parité 100 % avec ESP32 & Sign Studio** : Même format binaire `VSG1`, même schéma de 15 paramètres en rotation, mêmes routes REST, parité trilingue `EN`/`FR`/`ES` et même rendu optique 60 FPS entre Web, ESP32, ESP32-S3 et Raspberry Pi.
- **Hot-Path Zéro-Allocation Prouvé par Test** : `test_vsg1_vector_sign_zero_allocation_3d_extrusion_wide_cube_and_preemption` valide le CRC-32 des 42 enseignes, zéro allocation sur H-Core et le cycle complet de préemption / reprise.
