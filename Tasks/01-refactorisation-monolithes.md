# Tâche 1 : Découpage des fichiers monolithiques

## Objectif
Réduire la taille des fichiers devenus trop volumineux pour accélérer la compilation incrémentale en Rust, faciliter la revue de code et isoler les responsabilités sans changer le comportement fonctionnel.

## Fichiers concernés
- `crates/deezer-tui/src/client.rs` (~254 Ko)
- `crates/deezer-tui/src/daemon.rs` (~198 Ko)
- `crates/deezer-tui/src/ui/popup.rs` (~80 Ko)
- `crates/deezer-core/src/api/gateway.rs` (~73 Ko)

## Plan d'implémentation
1. **Découper `crates/deezer-tui/src/client.rs` en module `client/` :**
   - `client/mod.rs` : boucle principale, point d'entrée.
   - `client/state.rs` : structures d'état de l'application (`AppState`, onglets, sélections).
   - `client/input.rs` : gestion des événements clavier et souris.
   - `client/handlers.rs` : traitement des messages reçus du daemon.
   - `client/actions.rs` : actions utilisateur (lecture, favoris, navigation, popups).
2. **Découper `crates/deezer-tui/src/daemon.rs` en module `daemon/` :**
   - `daemon/mod.rs` : démarrage IPC et boucle serveur.
   - `daemon/handlers.rs` : dispatch des commandes du `protocol.rs`.
   - `daemon/playback.rs` : pilotage de `deezer-core` (`engine.rs`, file d'attente, transitions).
   - `daemon/downloads.rs` : gestion des téléchargements hors-ligne en tâche de fond.
3. **Découper `crates/deezer-tui/src/ui/popup.rs` en module `ui/popup/` :**
   - `ui/popup/mod.rs` : routeur de rendu des popups.
   - Regrouper par domaine : `settings.rs`, `playlists.rs`, `help.rs`, `eq.rs`, `dialogs.rs` (erreurs/confirmations).
4. **Découper `crates/deezer-core/src/api/gateway.rs` en module `api/gateway/` :**
   - `mod.rs` (client HTTP, auth, helpers communs) + fichiers par domaine (`search.rs`, `library.rs`, `catalog.rs`, `radio.rs`).

## Critères de validation
- `cargo check --workspace` et `cargo test --workspace` passent sans erreur.
- Aucune régression fonctionnelle sur la navigation, le login, la lecture ou les popups.
- Conserver les exports publics existants (`pub use ...`) pour ne pas casser le reste du code.