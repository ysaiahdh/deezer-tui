# Tâche 7 : Paroles synchronisées (LRC) & Visualiseur audio en temps réel (FFT)

## Objectif
Ajouter des fonctionnalités immersives pendant l'écoute : l'affichage des paroles synchronisées et un spectre audio dans le terminal.

## Fichiers concernés
- `crates/deezer-core/src/player/engine.rs` (extraction optionnelle des samples PCM pour la FFT)
- `crates/deezer-tui/src/ui/` (nouvelles vues `lyrics.rs` et `visualizer.rs`)
- `crates/deezer-tui/src/protocol.rs` et `daemon.rs`

## Plan d'implémentation
1. **Paroles synchronisées (LRC) :**
   - Créer un module de récupération des paroles (API Deezer si disponible, avec fallback sur l'API publique **LRCLIB**).
   - Parser le format `.lrc` (timestamps `[mm:ss.xx]`).
   - Créer une vue/popup dédiée centrant la ligne active en surbrillance et permettant de *seek* en appuyant sur `Entrée` sur un vers.
2. **Visualiseur audio en temps réel (FFT) :**
   - Exposer un petit buffer de magnitudes FFT (optionnel, activé uniquement quand la vue est ouverte pour économiser le CPU).
   - Dessiner un spectre en barres Unicode/Braille (façon CAVA léger) intégrable dans la barre de lecture ou en vue plein écran (*Now Playing*).

## Critères de validation
- Quand le visualiseur est fermé, la consommation CPU liée à la FFT est nulle.
- Les paroles défilent de façon fluide et restent synchronisées après un *seek* manuel.