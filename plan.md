# Plan — Thème « Liquid Glass » adaptatif (palette extraite de la pochette)

## Constat d'architecture (exploration)

- **Toutes les vues UI passent déjà par les accesseurs `Theme::`** (`theme.rs`) : accent,
  secondaire, surfaces, bordures, gradient, tabs, highlight. Aucune couleur Liquid Glass
  n'est codée en dur hors `theme.rs` (vérifié par grep). → Injecter la palette adaptative
  **dans `theme.rs`** met à jour tout le TUI sans toucher aux ~20 fichiers de vues.
- Les bordures arrondies sont **déjà** gatinggées par `Theme::rounded_ui()` sur les panneaux
  principaux (barre d'onglets, filtre, tableaux, barre lecteur, paroles, popups). Seule la
  **visualisation** (`ui/visualizer.rs`) utilise encore une bordure `Plain` → à harmoniser.
- La pochette du morceau en cours est accessible via `TrackData.album_picture`
  (`ALB_PICTURE`), avec le même pattern d'URL que `mpris.rs`/`smtc.rs` :
  `https://e-cdns-images.dzcdn.net/images/cover/{album_picture}/256x256-000000-80-0-0.jpg`.
- Le client possessionne déjà un canal `image_tx/image_rx` + cache pour les pochettes
  d'overlay (`client/handlers.rs::maybe_fetch_cover_image`) → même pattern réutilisé pour
  la pochette du morceau en cours.
- `image = 0.25` (jpeg+png) déjà dépendance du crate `deezer-tui` ; aucune dépendance
  lourde ajoutée (extraction maison : quantification RGB + HSL, ~80 lignes).

## Décision de placement

Le helper va dans **`crates/deezer-tui/src/adaptive_color.rs`** (racine du crate, à côté de
`theme.rs`) et non `ui/adaptive_color.rs` : le type `AdaptivePalette` doit être consommé par
`theme.rs` (module racine) — le mettre sous `ui/` créerait une dépendance inversée
`theme → ui` inutile. La logique d'extraction reste identique à la suggestion.

## Implémentation

### 1. Nouveau module `src/adaptive_color.rs`

- `#[derive(Debug, Clone, Copy)] pub struct AdaptivePalette` avec les couleurs dérivées
  (toutes `ratatui::style::Color`, donc `Copy`) :
  - `accent` — couleur vive dominante, lisible sur fond sombre ;
  - `secondary` — variante décalée en teinte (≥ 40°) ou teinte douce de l'accent ;
  - `surface` — teinte verre : hue dominante, S ≈ 0,30, **L ≈ 0,07** (très sombre, désaturée) ;
  - `surface_elevated` — idem avec L ≈ 0,11 (lignes sélectionnées, pills actifs) ;
  - `border` — hairline inactif : hue dominante, S réduite (~0,4×), L ≈ 0,30 ;
  - `border_focused` — « reflet verre » : hue accent, S ≈ 0,55, **L ≈ 0,74** (éclairci).
- `pub fn extract(img: &image::DynamicImage) -> AdaptivePalette` :
  1. `DynamicImage::thumbnail(48)` (préserve le ratio) puis itération des pixels RGBA8 ;
  2. quantification en seaux RGB 8×8×8 (`r >> 5`…), score = count × poids de saturation
     (privilégier les couleurs vives, pénaliser gris/noir/blanc quasi neutres) ;
  3. meilleur seau → couleur moyenne → conversion **RGB→HSL** maison (helpers
     `rgb_to_hsl` / `hsl_to_rgb`, aucune crate ajoutée) ;
  4. **bornes de contraste** sur fond sombre : L ∈ [0,55 ; 0,78], S ∈ [0,35 ; 0,92] pour
     l'accent ; `secondary` : premier seau dont la distance de hue ≥ 40° (mêmes bornes,
     L un cran plus bas) ; repli = hue(accent) + 45° ;
  5. dérivations `surface` / `surface_elevated` / `border` / `border_focused` par HSL.
- **Tests unitaires** (`#[cfg(test)]`) :
  - image unie rouge → accent teinte rouge, L bornée ≥ seuil ;
  - image très sombre (tout ~rgb(5,5,5)) → accent reste lisible (plancher de luminance) ;
  - image grise neutre → palette désaturée mais valide (pas de panic, S/S bornés) ;
  - `secondary` décalée en teinte de l'accent ;
  - vérification des bornes de contraste (L/S dans les intervalles) sur plusieurs entrées.

### 2. `src/theme.rs` — injection adaptative

- Nouveau thread-local `ADAPTIVE_PALETTE: Cell<Option<AdaptivePalette>>` (même pattern que
  `CURRENT_THEME`) + `Theme::set_adaptive_palette(Option<AdaptivePalette>)` et
  `Theme::adaptive_palette()`.
- Dans les accesseurs, quand `current() == ThemeId::LiquidGlass` **et** palette presente :
  - `primary()` → `accent` (ligne active, titre en cours, indicateur `▸` des paroles, onglet actif via `tab_active()` → `border_focused` comme aujourd'hui) ;
  - `secondary()` → `secondary` (barre de progression via `gradient_color`, volume, badges) ;
  - `surface()` / `surface_elevated()` → teintes verre adaptatives ;
  - `border_color()` / `border_focused_color()` → hairline / reflet verre adaptatifs ;
  - `gradient_color()` continue d'interpoler `primary → secondary` (automatique) ;
  - `bg()` reste `Color::Reset` (transparence acrylique du terminal préservée) ;
  - textes (`text_color`, `text_dim_color`), `success`, `error` inchangés.
- **Repli propre** : palette `None` (pas de pochette / chargement / autre thème) →
  valeurs Liquid Glass par défaut existantes (cyan glacier / lavande). Les thèmes
  non-LiquidGlass ignorent la palette.
- **Tests** : `set_adaptive_palette(Some(..))` + LiquidGlass → accesseurs renvoient les
  couleurs adaptatives ; `None` → défauts ; thème DarkPurple avec palette posée → inchangé ;
  les tests existants (`liquid_glass_uses_transparent_frosted_palette`, gradient) passent
  toujours car ils tournent sans palette.

### 3. Câblage client (une extraction par pochette, jamais par frame)

- `client/state.rs` : champs client-only dans `ViewState` :
  `adaptive_palette: Option<AdaptivePalette>` et `palette_url: String`
  (initialisés vides/`None` dans `from_snapshot`). Pas de champ dans le snapshot daemon.
- `client/mod.rs` : champs `Client` `palette_tx / palette_rx`
  (`mpsc::unbounded_channel`, même shape que `image_tx/rx`) ; dans la boucle, drain à côté
  de celui des images : à réception de `(url, palette)` si `url == view.palette_url` →
  `view.adaptive_palette = Some(palette)`, `Theme::set_adaptive_palette(Some(..))`,
  `needs_redraw = true`.
- `client/handlers.rs` : nouvelle méthode `Client::maybe_fetch_track_palette(&mut self) -> bool`
  à côté de `maybe_fetch_cover_image` :
  - `current_track` absent ou `album_picture` vide → reset propre : `adaptive_palette = None`,
    `palette_url` vidé, `Theme::set_adaptive_palette(None)`, retourne si l'état a changé ;
  - URL construite depuis `album_picture` (format 256×256 comme MPRIS/SMTC) ;
  - si `url == view.palette_url` → `false` (**pas de recalcul** : même album entre deux
    morceaux = pas de re-téléchargement ni de re-extraction) ;
  - sinon : marque l'URL, `tokio::spawn` (reqwest → `image::load_from_memory` →
    `adaptive_color::extract` → envoi sur `palette_tx`) ; l'extraction tourne hors du
    thread de rendu.
  - Appelée dans la boucle principale à chaque itération (à côté des appels existants de
    `maybe_fetch_cover_image`), donc après chaque snapshot : transition de morceau
    déclenche le fetch, les ticks suivants sont des no-op.
- Changement de thème via les settings (`Theme::set`) : la palette thread-local persiste ;
  repasser sur Liquid Glass la réapplique automatiquement (gating dans les accesseurs).

### 4. Harmonisation « cartes flottantes » (`ui/`)

- `ui/visualizer.rs` : ajouter `BorderType::Rounded` quand `Theme::rounded_ui()` (seul
  panneau glass encore en bordure `Plain`).
- Vérification (grep) que barre d'onglets, zone de filtre, liste principale, barre lecteur,
  paroles et popups utilisent déjà `rounded_ui()` + `Theme::surface()` — confirmé, aucun
  autre changement de vue nécessaire.

### 5. `CHANGELOG.md`

- Une entrée sous `[Unreleased] → Added` (style court, côté utilisateur, en français) :
  thème Liquid Glass dont les couleurs s'adaptent à la pochette du morceau en cours.

## Hors scope

- `deezer-core` n'est pas touché (règle de séparation respectée : tout est côté client/TUI).
- Pas de persistance de la palette (recalculée au démarrage si lecture en cours).
- Les autres thèmes gardent leur palette statique.

## Validation

```powershell
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --workspace
cargo build --release
```

(Shell bash de l'agent : commandes séparées / `;`, jamais `&&`.)
Note : le projet cible Linux/macOS (WSL2 sous Windows) ; si un échec de compilation
spécifique Windows apparaît (code `cfg(unix)`), il sera signalé plutôt que « corrigé »
hors scope.

## Résumé des fichiers

| Fichier | Action |
|---|---|
| `crates/deezer-tui/src/adaptive_color.rs` | **nouveau** — extraction palette + helpers HSL + tests |
| `crates/deezer-tui/src/main.rs` | +1 ligne : `mod adaptive_color;` |
| `crates/deezer-tui/src/theme.rs` | thread-local palette adaptative + overrides Liquid Glass + tests |
| `crates/deezer-tui/src/client/state.rs` | champs `adaptive_palette` / `palette_url` |
| `crates/deezer-tui/src/client/mod.rs` | canaux `palette_tx/rx` + drain dans la boucle |
| `crates/deezer-tui/src/client/handlers.rs` | `maybe_fetch_track_palette()` + reset |
| `crates/deezer-tui/src/ui/visualizer.rs` | `BorderType::Rounded` sous `rounded_ui()` |
| `CHANGELOG.md` | entrée `[Unreleased]` |
