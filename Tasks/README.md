# Index des tâches — `deezer-tui`

Ce dossier regroupe les chantiers d'optimisation et de nouvelles fonctionnalités prêts à être confiés à **opencode** (ex. *"Occupe-toi de `Tasks/01-refactorisation-monolithes.md`"*).

| Fichier | Chantier | Priorité | Impact principal |
| :--- | :--- | :--- | :--- |
| `01-refactorisation-monolithes.md` | **Refactorisation des fichiers monolithiques** (`client.rs`, `daemon.rs`, `popup.rs`, `gateway.rs`) | Haute | Maintenabilité & vitesse de compilation |
| `02-fluidite-rendu-i18n.md` | **Fluidité du rendu (`dirty` flag) & optimisation `i18n.rs`** | Haute | Performance CPU & réactivité UI |
| `03-prefetch-resilience-cache.md` | **Prefetch audio, résilience réseau & Cache LRU** | Haute | Fluidité de lecture & navigation instantanée |
| `04-command-palette-recherche.md` | **Command Palette (`Ctrl+K` / `:`) & recherche locale (`/`)** | Moyenne | Ergonomie clavier |
| `05-ergonomie-terminal-ux.md` | **UX Terminal : Souris, Historique, Mini-player, Toasts & Queue** | Moyenne | Confort d'utilisation quotidien |
| `06-audio-core-eq-crossfade.md` | **Améliorations Audio Core : Crossfade, ReplayGain, EQ & périphériques** | Moyenne | Qualité audio & contrôle |
| `07-paroles-lrc-visualiseur-fft.md` | **Paroles synchronisées (LRC) & Visualiseur audio (FFT)** | Basse / Fun | Nouvelles fonctionnalités visuelles |
| `08-cli-ctl-discord-sleep-timer.md` | **Contrôle CLI (`ctl`), Discord Rich Presence & Sleep Timer** | Basse / Intégration | Écosystème & automatisation |
| `09-stats-offline-import-export.md` | **Statistiques locales, Offline avancé, Import/Export & Multi-profils** | Basse / Bonus | Fonctionnalités avancées |

## Correspondance avec les anciens noms
- `tache1.md` → `01-refactorisation-monolithes.md`
- `tache2.md` → `02-fluidite-rendu-i18n.md`
- `tache3.md` → `03-prefetch-resilience-cache.md`
- `tache4.md` → `04-command-palette-recherche.md`
- `tache5.md` → `05-ergonomie-terminal-ux.md`
- `tache6.md` → `06-audio-core-eq-crossfade.md`
- `tache7.md` → `07-paroles-lrc-visualiseur-fft.md`
- `tache8.md` → `08-cli-ctl-discord-sleep-timer.md`
- `tache9.md` → `09-stats-offline-import-export.md`

## Commande rapide pour tout renommer dans le terminal
```bash
cd Tasks
mv tache1.md 01-refactorisation-monolithes.md
mv tache2.md 02-fluidite-rendu-i18n.md
mv tache3.md 03-prefetch-resilience-cache.md
mv tache4.md 04-command-palette-recherche.md
mv tache5.md 05-ergonomie-terminal-ux.md
mv tache6.md 06-audio-core-eq-crossfade.md
mv tache7.md 07-paroles-lrc-visualiseur-fft.md
mv tache8.md 08-cli-ctl-discord-sleep-timer.md
mv tache9.md 09-stats-offline-import-export.md
```

## Ordre recommandé
1. Commencer par **`01-refactorisation-monolithes.md`** pour découper proprement les gros fichiers.
2. Enchaîner avec **`02-fluidite-rendu-i18n.md`** et **`03-prefetch-resilience-cache.md`**.
3. Piocher ensuite librement de `04` à `09` selon tes envies.