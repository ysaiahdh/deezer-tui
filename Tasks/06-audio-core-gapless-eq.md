# Tâche 6 : Améliorations Audio Core (`deezer-core`)

## Objectif
Enrichir le moteur audio pour offrir une qualité d'écoute et un contrôle dignes d'un lecteur audiophile.

## Fichiers concernés
- `crates/deezer-core/src/player/engine.rs`
- `crates/deezer-core/src/player/eq.rs`
- `crates/deezer-core/src/config.rs`
- `crates/deezer-tui/src/ui/popup.rs` (interface EQ et sélection audio)

## Plan d'implémentation
1. **Gapless Playback & Crossfade réglable :**
   - Supporter un fondu enchaîné optionnel (configurable de 0 à 12 secondes) dans `engine.rs`.
   - En mode 0s, enchaîner proprement les samples du morceau suivant pré-chargé (*gapless*).
2. **Normalisation du volume (ReplayGain / LUFS) :**
   - Appliquer un gain de normalisation si les métadonnées sont disponibles ou via une estimation simple, configurable on/off dans `config.rs`.
3. **Presets d'égaliseur & bypass rapide :**
   - Ajouter des presets dans `eq.rs` : `Plat`, `Basse`, `Rock`, `Voix`, `Casque`.
   - Permettre l'import/export de courbes personnalisées dans la config.
   - Ajouter un raccourci rapide (`e`) pour activer/désactiver (bypass) l'EQ instantanément.
   - Afficher une représentation visuelle simple de la courbe dans le popup EQ.
4. **Sélection du périphérique de sortie audio à chaud :**
   - Lister les sorties audio disponibles et permettre d'en changer depuis un popup sans redémarrer le daemon.
5. **Options d'écoute supplémentaires :**
   - Contrôle de la vitesse de lecture (pratique pour les podcasts).
   - Mode **Mono** et balance gauche/droite (L/R).

## Critères de validation
- Le crossfade fonctionne sans craquement audio.
- Le changement de périphérique de sortie s'effectue proprement en cours de lecture ou en pause.
- Les presets EQ modifient immédiatement le son perçu.