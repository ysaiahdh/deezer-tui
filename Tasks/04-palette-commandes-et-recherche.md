# Tâche 4 : Command Palette (`Ctrl+K` / `:`) & Recherche incrémentale locale (`/`)

## Objectif
Rendre toutes les actions de `deezer-tui` accessibles au clavier en quelques frappes, sans devoir mémoriser l'ensemble des raccourcis.

## Fichiers concernés
- `crates/deezer-tui/src/ui/popup.rs` (ou `ui/popup/command_palette.rs`)
- `crates/deezer-tui/src/client.rs` (gestion des entrées clavier et filtres)
- `crates/deezer-tui/src/ui/favorites.rs`, `downloads.rs`, `search.rs`, etc.

## Plan d'implémentation
1. **Command Palette floue (`Ctrl+K` ou `:`) :**
   - Créer un popup listant toutes les commandes disponibles (navigation vers onglets, thèmes, presets EQ, vider la file, télécharger l'album courant, toggle shuffle/repeat, ouvrir les paramètres, etc.).
   - Implémenter un filtrage *fuzzy* en temps réel à mesure que l'utilisateur tape.
   - Afficher le raccourci clavier associé à droite de chaque action.
2. **Recherche incrémentale locale (`/`) :**
   - Permettre de taper `/` dans les longues listes (favoris, playlists, résultats de recherche, téléchargements, aide `?`).
   - Filtrer dynamiquement les éléments affichés sans déclencher de requête réseau.
   - `Entrée` valide la sélection filtrée, `Échap` quitte le filtre et restaure la liste complète.

## Critères de validation
- `Ctrl+K` (ou `:`) ouvre la palette depuis n'importe quel écran (hors saisie texte).
- Le filtrage est instantané et ne bloque pas la lecture.
- `/` fonctionne de manière uniforme sur toutes les listes principales.