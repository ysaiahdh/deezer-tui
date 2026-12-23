# Tâche 2 : Fluidité du rendu (`dirty` flag) & optimisation de `i18n.rs`

## Objectif
Réduire l'utilisation CPU au repos quand la musique tourne en arrière-plan et supprimer les allocations ou lookups inutiles à chaque frame de rendu.

## Fichiers concernés
- `crates/deezer-tui/src/client.rs` (ou `client/mod.rs`)
- `crates/deezer-tui/src/i18n.rs` (~98 Ko)
- `crates/deezer-tui/src/ui/*.rs`

## Plan d'implémentation
1. **Rendu piloté par un drapeau `dirty` :**
   - Ajouter un booléen `needs_redraw: bool` dans l'état du client.
   - Ne déclencher `terminal.draw(...)` que si `needs_redraw == true`.
   - Mettre `needs_redraw = true` uniquement lors de :
     - un événement clavier/souris/resize ;
     - une réponse/événement du daemon changeant l'état visible ;
     - un changement effectif de la seconde affichée sur la barre de progression ;
     - l'expiration d'un toast/animation active.
2. **Optimisation de `i18n.rs` :**
   - Remplacer les lookups par chaînes/HashMap dans la boucle de rendu par un `enum TextKey` ou des structs/méthodes retournant `&'static str` selon la langue courante.
   - Éviter tout `format!` ou `.to_string()` inutile pour les labels statiques de l'interface.
3. **Décodage asynchrone des images / pochettes (si applicable) :**
   - S'assurer que tout traitement d'image ou de redimensionnement s'exécute sur un thread dédié (via channel) pour ne jamais bloquer la boucle d'événements TUI.

## Critères de validation
- L'utilisation CPU en lecture continue (sans interaction) diminue nettement.
- L'interface reste instantanée lors des saisies rapides et des redimensionnements de terminal.
- Tous les textes traduits s'affichent correctement dans toutes les langues supportées.