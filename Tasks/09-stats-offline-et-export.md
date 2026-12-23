# Tâche 9 : Statistiques locales ("Mini Wrapped"), Offline avancé, Import/Export & Multi-profils

## Objectif
Ajouter des outils de gestion de bibliothèque avancés, 100 % locaux et respectueux de la vie privée.

## Fichiers concernés
- `crates/deezer-core/src/offline.rs`
- `crates/deezer-tui/src/web_login.rs`
- `crates/deezer-tui/src/release_notes.rs`
- `crates/deezer-tui/src/ui/downloads.rs`

## Plan d'implémentation
1. **Statistiques locales d'écoute ("Mini Wrapped") :**
   - Logger localement (ex. SQLite ou fichier léger) les morceaux écoutés (date, artiste, titre, durée écoutée).
   - Ajouter une vue affichant : Top artistes, Top titres du mois, temps total d'écoute.
2. **Gestion avancée hors-ligne (`offline.rs`) :**
   - Option de synchronisation automatique d'une ou plusieurs playlists favorites au lancement.
   - Limite de taille disque configurable avec nettoyage automatique (LRU) des pistes les plus anciennes.
   - Fallback sur les fichiers locaux existants en cas de perte de connexion.
3. **Partage presse-papiers & Import/Export de playlists :**
   - Raccourci `y` pour copier l'URL Deezer du morceau/album (ou au format Markdown `[Artiste - Titre](url)`).
   - Export/Import des playlists au format **M3U**, **CSV** ou **JSON**.
4. **Multi-profils & diagnostics de connexion :**
   - Permettre de sauvegarder/switcher entre plusieurs comptes ou profils.
   - Améliorer le message d'erreur dans `web_login.rs` si le port local est déjà occupé.
5. **Vérification de mise à jour (non intrusive) :**
   - Exploiter `release_notes.rs` pour vérifier discrètement si une nouvelle version est disponible et afficher le changelog dans le TUI.
6. **Amélioration Flow / Smart Radio :**
   - Bouton rapide *"Lancer une radio depuis ce titre/artiste"* depuis n'importe quelle liste.
   - Option pour bannir/bloquer un titre ou un artiste des recommandations Flow.

## Critères de validation
- Les données de statistiques restent strictement locales.
- L'export/import de playlists fonctionne sans perte d'ordre des pistes.