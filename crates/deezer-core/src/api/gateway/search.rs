use super::*;

impl DeezerClient {
    /// Search for tracks.
    pub async fn search(&self, query: &str) -> Result<SearchResults, DeezerError> {
        let key = format!("search:{query}");
        if let Some(results) = self.cache_get(&key) {
            debug!(query, "search: cache hit");
            return Ok(results);
        }
        let results = self.fetch_search(query).await?;
        self.cache_put(&key, &results);
        Ok(results)
    }

    async fn fetch_search(&self, query: &str) -> Result<SearchResults, DeezerError> {
        let params = json!({
            "query": query,
            "filter": "ALL",
            "output": "TRACK",
            "start": 0,
            "nb": 40,
        });

        let results = self.gw_call("deezer.pageSearch", params).await?;

        let track_results = results
            .get("TRACK")
            .ok_or_else(|| DeezerError::Api("Missing 'TRACK' in search results".into()))?;

        serde_json::from_value(track_results.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse search results: {e}")))
    }

    /// Search and return results as DisplayItems for a specific category.
    pub async fn search_category(
        &self,
        query: &str,
        category: &str,
    ) -> Result<Vec<DisplayItem>, DeezerError> {
        let key = format!("search_category:{category}:{query}");
        if let Some(items) = self.cache_get(&key) {
            debug!(query, category, "search_category: cache hit");
            return Ok(items);
        }
        let items = self.fetch_search_category(query, category).await?;
        self.cache_put(&key, &items);
        Ok(items)
    }

    async fn fetch_search_category(
        &self,
        query: &str,
        category: &str,
    ) -> Result<Vec<DisplayItem>, DeezerError> {
        // Use the public API for album search (richer data: nested artist, nb_tracks).
        if category == "ALBUM" {
            return self.search_albums_public(query).await;
        }

        let params = json!({
            "query": query,
            "filter": "ALL",
            "output": "TRACK",
            "start": 0,
            "nb": 40,
        });

        let results = self.gw_call("deezer.pageSearch", params).await?;

        match category {
            "TRACK" => {
                let section = results.get("TRACK");
                let tracks: Vec<TrackData> = parse_search_section(section)?;
                Ok(tracks.iter().map(DisplayItem::from_track).collect())
            }
            "ARTIST" => {
                let section = results.get("ARTIST");
                let artists: Vec<ArtistData> = parse_search_section(section)?;
                Ok(artists.iter().map(DisplayItem::from_artist).collect())
            }
            "PLAYLIST" => {
                let section = results.get("PLAYLIST");
                let playlists: Vec<PlaylistData> = parse_search_section(section)?;
                Ok(playlists.iter().map(DisplayItem::from_playlist).collect())
            }
            "SHOW" => {
                let section = results.get("SHOW");
                let podcasts: Vec<PodcastData> = parse_search_section(section)?;
                Ok(podcasts.iter().map(DisplayItem::from_podcast).collect())
            }
            "EPISODE" => {
                let section = results.get("EPISODE");
                let episodes: Vec<EpisodeData> = parse_search_section(section)?;
                Ok(episodes.iter().map(DisplayItem::from_episode).collect())
            }
            "USER" => {
                let section = results.get("USER");
                let profiles: Vec<ProfileData> = parse_search_section(section)?;
                Ok(profiles.iter().map(DisplayItem::from_profile).collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Search every category at once for the "All" view: the top result first,
    /// then the best few hits of each type. One `deezer.pageSearch` call.
    pub async fn search_all(&self, query: &str) -> Result<Vec<DisplayItem>, DeezerError> {
        let key = format!("search_all:{query}");
        if let Some(items) = self.cache_get(&key) {
            debug!(query, "search_all: cache hit");
            return Ok(items);
        }
        let items = self.fetch_search_all(query).await?;
        self.cache_put(&key, &items);
        Ok(items)
    }

    async fn fetch_search_all(&self, query: &str) -> Result<Vec<DisplayItem>, DeezerError> {
        let params = json!({
            "query": query,
            "filter": "ALL",
            "output": "TRACK",
            "start": 0,
            "nb": 40,
        });
        // The gateway's ALBUM section is unreliable (often empty), so albums
        // come from the public API, as in the Albums category.
        let (results, albums) = tokio::join!(
            self.gw_call("deezer.pageSearch", params),
            self.search_albums_public(query),
        );
        let albums = albums.unwrap_or_else(|e| {
            debug!(error = %e, "Album search failed, All results without albums");
            Vec::new()
        });
        Ok(build_all_results(&results?, albums))
    }

    /// Search albums via the Deezer public API (returns richer data than gw-light).
    async fn search_albums_public(&self, query: &str) -> Result<Vec<DisplayItem>, DeezerError> {
        let resp: serde_json::Value = self
            .http
            .get("https://api.deezer.com/search/album")
            .query(&[("q", query), ("limit", "40")])
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in album search".into()))?;

        let items = data
            .iter()
            .map(|entry| {
                let album_id = entry
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v.to_string());
                let title = entry.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let artist = entry
                    .get("artist")
                    .and_then(|a| a.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let nb_tracks = entry.get("nb_tracks").and_then(|v| v.as_u64()).unwrap_or(0);

                DisplayItem {
                    col1: title.to_string(),
                    col2: artist.to_string(),
                    col3: String::new(),
                    col4: nb_tracks.to_string(),
                    track: None,
                    album_id,
                    playlist_id: None,
                    artist_id: None,
                    show_id: None,
                    kind: None,
                }
            })
            .collect();

        Ok(items)
    }
}

/// How many hits of each type the "All" search view keeps.
const ALL_TRACKS: usize = 10;

const ALL_ARTISTS: usize = 5;

const ALL_ALBUMS: usize = 5;

const ALL_PLAYLISTS: usize = 5;

const ALL_PODCASTS: usize = 3;

const ALL_EPISODES: usize = 3;

const ALL_PROFILES: usize = 3;

/// Parse one raw search entry of the given section type into a `DisplayItem`.
fn parse_search_entry(kind: &str, entry: &serde_json::Value) -> Option<DisplayItem> {
    let entry = entry.clone();
    let item = match kind {
        "TRACK" => DisplayItem::from_track(&serde_json::from_value(entry).ok()?),
        "ARTIST" => DisplayItem::from_artist(&serde_json::from_value(entry).ok()?),
        "ALBUM" => DisplayItem::from_album(&serde_json::from_value(entry).ok()?),
        "PLAYLIST" => DisplayItem::from_playlist(&serde_json::from_value(entry).ok()?),
        "SHOW" => DisplayItem::from_podcast(&serde_json::from_value(entry).ok()?),
        "EPISODE" => DisplayItem::from_episode(&serde_json::from_value(entry).ok()?),
        "USER" => DisplayItem::from_profile(&serde_json::from_value(entry).ok()?),
        _ => return None,
    };
    Some(item)
}

/// Identity of a result across sections, to drop the top result's duplicate.
fn item_key(item: &DisplayItem) -> Option<(ItemKind, String)> {
    let id = item
        .track
        .as_ref()
        .map(|t| t.track_id.clone())
        .or_else(|| item.artist_id.clone())
        .or_else(|| item.album_id.clone())
        .or_else(|| item.playlist_id.clone())
        .or_else(|| item.show_id.clone())?;
    Some((item.kind(), id))
}

/// Build the mixed "All" result list from a `deezer.pageSearch` response,
/// with albums supplied separately (public API search).
pub(super) fn build_all_results(
    results: &serde_json::Value,
    albums: Vec<DisplayItem>,
) -> Vec<DisplayItem> {
    let mut items: Vec<DisplayItem> = Vec::new();
    let push_unique = |items: &mut Vec<DisplayItem>, item: DisplayItem| {
        let key = item_key(&item);
        if key.is_none() || !items.iter().any(|i| item_key(i) == key) {
            items.push(item);
        }
    };

    // TOP_RESULT: entries tagged with their type in `__TYPE__`.
    if let Some(top) = results.get("TOP_RESULT").and_then(|v| v.as_array()) {
        for entry in top {
            let kind = entry
                .get("__TYPE__")
                .and_then(|v| v.as_str())
                .map(str::to_ascii_uppercase)
                .unwrap_or_default();
            if let Some(item) = parse_search_entry(&kind, entry) {
                items.push(item);
            }
        }
    }

    let sections = [
        ("TRACK", ALL_TRACKS),
        ("ARTIST", ALL_ARTISTS),
        ("ALBUM", ALL_ALBUMS),
        ("PLAYLIST", ALL_PLAYLISTS),
        ("SHOW", ALL_PODCASTS),
        ("EPISODE", ALL_EPISODES),
        ("USER", ALL_PROFILES),
    ];
    let mut albums = Some(albums);
    for (key, limit) in sections {
        if key == "ALBUM" {
            for item in albums.take().unwrap_or_default().into_iter().take(limit) {
                push_unique(&mut items, item);
            }
            continue;
        }
        let Some(data) = results
            .get(key)
            .and_then(|s| s.get("data"))
            .and_then(|d| d.as_array())
        else {
            continue;
        };
        for entry in data.iter().take(limit) {
            if let Some(item) = parse_search_entry(key, entry) {
                push_unique(&mut items, item);
            }
        }
    }

    items.into_iter().map(DisplayItem::into_all_row).collect()
}

fn parse_search_section<T: serde::de::DeserializeOwned>(
    section: Option<&serde_json::Value>,
) -> Result<Vec<T>, DeezerError> {
    let section =
        section.ok_or_else(|| DeezerError::Api("Section not found in search results".into()))?;
    let data = section
        .get("data")
        .ok_or_else(|| DeezerError::Api("Missing 'data' in search section".into()))?;
    serde_json::from_value(data.clone())
        .map_err(|e| DeezerError::Api(format!("Failed to parse search section: {e}")))
}
