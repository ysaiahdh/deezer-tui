# Tâche 5 : Ergonomie Terminal (Souris, Historique, Mini-player, Toasts, Queue & Thèmes)

## Objectif
Polir l'expérience utilisateur quotidienne dans le terminal pour la rendre plus intuitive, flexible et agréable.

## Fichiers concernés
- `crates/deezer-tui/src/client.rs`
- `crates/deezer-tui/src/ui/mod.rs`
- `crates/deezer-tui/src/ui/player.rs`
- `crates/deezer-tui/src/ui/common.rs`
- `crates/deezer-tui/src/theme.rs`
- `crates/deezer-core/src/config.rs`

## Plan d'implémentation
1. **Support souris complet :**
   - Clic sur les boutons play/pause/next/prev.
   - Clic (ou drag) sur la barre de progression pour *seek*.
   - Molette sur la barre de volume pour ajuster le son.
   - Double-clic sur une piste pour la lancer, clic droit pour ouvrir le menu contextuel.
2. **Historique de navigation (`Alt+←` / `Alt+→` / `Backspace`) :**
   - Maintenir une pile des vues visitées incluant l'onglet, l'entité (artiste/album) et **l'index de scroll exact**.
3. **Mode compact / mini-player (`z` ou flag CLI `--mini`) :**
   - Un layout minimaliste adapté aux petits splits `tmux`/terminal (titre, artiste, barre de progression, contrôles essentiels) qui ne casse pas l'affichage.
4. **Aide contextuelle dynamique & Toasts non bloquants :**
   - Footer adaptatif affichant uniquement les 4-5 raccourcis utiles pour l'écran actif.
   - Remplacer les popups mineurs (*"Ajouté aux favoris"*, *"Copié"*, *"Téléchargement terminé"*) par des **toasts temporaires** en coin d'écran.
5. **Éditeur de file d'attente (Queue) :**
   - Déplacer un titre vers le haut/bas (`J`/`K` ou `Shift+↑`/`↓`).
   - Ajouter deux actions distinctes : *"Lire ensuite"* (juste après la piste en cours) vs *"Ajouter à la fin"*.
   - Action pour sauvegarder la file actuelle en tant que nouvelle playlist.
6. **Prévisualisation live des thèmes & éditeur de config :**
   - Dans le sélecteur de thèmes (`theme.rs`), appliquer le thème en direct lors du déplacement du curseur (revenir au thème précédent si annulé avec `Échap`).
   - Exposer les options principales de `config.rs` dans un écran/popup de paramètres.

## Critères de validation
- Le retour arrière restaure exactement la position de scroll précédente.
- Le mode mini-player s'affiche proprement même dans un terminal de très faible hauteur (ex. 5-8 lignes).
- Les toasts disparaissent automatiquement sans voler le focus clavier.