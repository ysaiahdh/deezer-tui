# Tâche 3 : Prefetch audio, résilience réseau & Cache LRU

## Objectif
Supprimer la latence entre deux morceaux, rendre la navigation dans les menus instantanée et améliorer la stabilité en cas de micro-coupure réseau.

## Fichiers concernés
- `crates/deezer-core/src/player/stream.rs`
- `crates/deezer-core/src/api/gateway.rs`
- `crates/deezer-tui/src/favorites_cache.rs`
- `crates/deezer-tui/src/daemon.rs`

## Plan d'implémentation
1. **Prefetch du morceau suivant :**
   - Dans `stream.rs` / `daemon.rs`, déclencher la résolution de l'URL et l'ouverture du flux du morceau suivant lorsque la piste en cours atteint ~75-80 % (ou les 20 dernières secondes).
   - Préparer la transition pour réduire au maximum le blanc sonore (base du *gapless playback*).
2. **Résilience réseau dans `stream.rs` :**
   - Ajouter une reconnexion automatique avec *exponential backoff* en cas de micro-coupure HTTP.
   - Rendre la taille du buffer circulaire configurable via `config.rs`.
   - Option : ajouter un mode `low-data` / fallback automatique vers une qualité inférieure si le débit réseau ne suffit pas.
3. **Cache LRU (mémoire + disque) pour `gateway.rs` :**
   - Mettre en cache les réponses des requêtes consultées fréquemment (détails d'artistes, albums, genres, résultats récents) avec un TTL configurable.
   - Ajouter un raccourci de rafraîchissement manuel (ex. `r` ou `F5`) qui contourne et met à jour le cache.
4. **Extension de `favorites_cache.rs` :**
   - Étendre la mise en cache locale aux **playlists** et à l'**historique des dernières recherches** pour un démarrage quasi instantané.

## Critères de validation
- Le passage d'un titre au suivant est quasi immédiat.
- Un retour sur un artiste/album déjà visité s'affiche sans temps de chargement.
- L'appui sur `r` force le rechargement depuis l'API.