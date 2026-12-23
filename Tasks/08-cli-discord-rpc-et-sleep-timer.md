# Tâche 8 : Contrôle CLI (`ctl`), Discord Rich Presence & Sleep Timer

## Objectif
Améliorer l'intégration de `deezer-tui` dans l'environnement système de l'utilisateur (barres de statut, raccourcis globaux, Discord, scripts).

## Fichiers concernés
- `crates/deezer-tui/src/main.rs`
- `crates/deezer-tui/src/protocol.rs`
- `crates/deezer-tui/src/daemon.rs`
- `crates/deezer-tui/Cargo.toml`

## Plan d'implémentation
1. **Sous-commandes CLI rapides (`ctl`) :**
   - Exploiter la communication existante avec `daemon.rs` pour exposer :
     - `deezer-tui ctl play-pause`
     - `deezer-tui ctl next` / `prev`
     - `deezer-tui ctl vol +5` / `-5` / `50`
     - `deezer-tui ctl status --format json` (idéal pour Waybar, Polybar, tmux statusline).
2. **Discord Rich Presence (optionnel) :**
   - Ajouter une dépendance optionnelle derrière un feature flag Cargo (`--features discord`).
   - Afficher le titre, l'artiste, l'album, la pochette et le temps restant sur Discord.
3. **Sleep Timer / Mode Focus :**
   - Permettre de programmer un arrêt automatique après `X` minutes ou à la fin du morceau en cours.
   - Appliquer un fondu sonore progressif sur les 10 dernières secondes avant l'arrêt.

## Critères de validation
- Les commandes `ctl` s'exécutent instantanément même sans ouvrir le TUI interactif.
- Le projet compile aussi bien avec que sans le feature flag `discord`.
- Le Sleep Timer s'affiche discrètement dans la barre de lecture lorsqu'il est actif.