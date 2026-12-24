use super::*;

impl DeezerClient {
    /// Get album details (title, artist, tracks, cover, release date) via the public API.
    pub async fn get_album_detail(&self, album_id: &str) -> Result<AlbumDetail, DeezerError> {
        let key = format!("album:{album_id}");
        if let Some(detail) = self.cache_get(&key) {
            debug!(album_id, "get_album_detail: cache hit");
            return Ok(detail);
        }
        let detail = self.fetch_album_detail(album_id).await?;
        self.cache_put(&key, &detail);
        Ok(detail)
    }

    async fn fetch_album_detail(&self, album_id: &str) -> Result<AlbumDetail, DeezerError> {
        let url = format!("https://api.deezer.com/album/{}", album_id);
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        if let Some(err) = resp.get("error") {
            return Err(DeezerError::Api(
                err.get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown album error")
                    .to_string(),
            ));
        }

        let title = resp
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artist = resp
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let nb_tracks = resp.get("nb_tracks").and_then(|v| v.as_u64()).unwrap_or(0);
        let release_date = resp
            .get("release_date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cover_url = resp
            .get("cover_xl")
            .or_else(|| resp.get("cover_big"))
            .or_else(|| resp.get("cover_medium"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let label = resp
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // The embedded "tracks" list is capped at 25 with no "next" link, so
        // fetch the dedicated tracks endpoint and follow its pagination.
        let mut track_ids: Vec<String> = Vec::new();
        let mut next_url = Some(format!(
            "https://api.deezer.com/album/{}/tracks?limit=1000",
            album_id
        ));
        while let Some(url) = next_url.take() {
            let page: serde_json::Value = self
                .http
                .get(&url)
                .send()
                .await
                .map_err(|e| DeezerError::Http(e.to_string()))?
                .json()
                .await
                .map_err(|e| DeezerError::Http(e.to_string()))?;
            if let Some(arr) = page.get("data").and_then(|d| d.as_array()) {
                track_ids.extend(
                    arr.iter().filter_map(|t| {
                        t.get("id").and_then(|v| v.as_u64()).map(|v| v.to_string())
                    }),
                );
            }
            next_url = page
                .get("next")
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }

        // Fetch full track data via gw-light (includes TRACK_TOKEN)
        let track_id_refs: Vec<&str> = track_ids.iter().map(|s| s.as_str()).collect();
        let tracks = if !track_id_refs.is_empty() {
            self.get_tracks(&track_id_refs).await.unwrap_or_default()
        } else {
            Vec::new()
        };

        Ok(AlbumDetail {
            album_id: album_id.to_string(),
            title,
            artist,
            nb_tracks,
            release_date,
            cover_url,
            label,
            tracks,
        })
    }

    /// Get artist details (name, fans, top tracks, albums) via the public API.
    pub async fn get_artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, DeezerError> {
        let key = format!("artist:{artist_id}");
        if let Some(detail) = self.cache_get(&key) {
            debug!(artist_id, "get_artist_detail: cache hit");
            return Ok(detail);
        }
        let detail = self.fetch_artist_detail(artist_id).await?;
        self.cache_put(&key, &detail);
        Ok(detail)
    }

    async fn fetch_artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, DeezerError> {
        // 1. Fetch artist info
        let url = format!("https://api.deezer.com/artist/{}", artist_id);
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        if let Some(err) = resp.get("error") {
            return Err(DeezerError::Api(
                err.get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Unknown artist error")
                    .to_string(),
            ));
        }

        let name = resp
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let nb_fan = resp.get("nb_fan").and_then(|v| v.as_u64()).unwrap_or(0);
        let picture_url = resp
            .get("picture_big")
            .or_else(|| resp.get("picture_medium"))
            .or_else(|| resp.get("picture_small"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // 2. Fetch top tracks
        let top_url = format!("https://api.deezer.com/artist/{}/top?limit=50", artist_id);
        let top_resp: serde_json::Value = self
            .http
            .get(&top_url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let track_ids: Vec<String> = top_resp
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.get("id").and_then(|v| v.as_u64()).map(|v| v.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let track_id_refs: Vec<&str> = track_ids.iter().map(|s| s.as_str()).collect();
        let top_tracks = if !track_id_refs.is_empty() {
            self.get_tracks(&track_id_refs).await.unwrap_or_default()
        } else {
            Vec::new()
        };

        // 3. Fetch albums (all types)
        let albums_url = format!(
            "https://api.deezer.com/artist/{}/albums?limit=500",
            artist_id
        );
        let albums_resp: serde_json::Value = self
            .http
            .get(&albums_url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let mut albums: Vec<ArtistAlbumEntry> = albums_resp
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|entry| {
                        let album_id = entry
                            .get("id")
                            .and_then(|v| v.as_u64())
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        let title = entry
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let release_date = entry
                            .get("release_date")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let fans = entry.get("fans").and_then(|v| v.as_u64()).unwrap_or(0);
                        let record_type = entry
                            .get("record_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("album")
                            .to_string();
                        let cover_url = entry
                            .get("cover_xl")
                            .or_else(|| entry.get("cover_big"))
                            .or_else(|| entry.get("cover_medium"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        ArtistAlbumEntry {
                            album_id,
                            title,
                            release_date,
                            fans,
                            record_type,
                            cover_url,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Sort by release date descending (newest first)
        albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));

        // 4. Fetch similar artists
        let related_url = format!(
            "https://api.deezer.com/artist/{}/related?limit=50",
            artist_id
        );
        let related_resp: serde_json::Value = self
            .http
            .get(&related_url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let similar_artists: Vec<SimilarArtistEntry> = related_resp
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|entry| {
                        let artist_id = entry
                            .get("id")
                            .and_then(|v| v.as_u64())
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        let name = entry
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let nb_fan = entry.get("nb_fan").and_then(|v| v.as_u64()).unwrap_or(0);
                        SimilarArtistEntry {
                            artist_id,
                            name,
                            nb_fan,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(ArtistDetail {
            artist_id: artist_id.to_string(),
            name,
            nb_fan,
            picture_url,
            top_tracks,
            albums,
            similar_artists,
        })
    }

    /// Get playlist details (title, creator, tracks).
    ///
    /// Uses the authenticated gateway rather than `api.deezer.com/playlist/{id}`:
    /// the public endpoint refuses private playlists with "An active access
    /// token must be used to query information about the current user", so
    /// opening one from the Playlists tab failed once #17 made them visible.
    pub async fn get_playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, DeezerError> {
        let key = format!("playlist:{playlist_id}");
        if let Some(detail) = self.cache_get(&key) {
            debug!(playlist_id, "get_playlist_detail: cache hit");
            return Ok(detail);
        }
        let detail = self.fetch_playlist_detail(playlist_id).await?;
        self.cache_put(&key, &detail);
        Ok(detail)
    }

    async fn fetch_playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, DeezerError> {
        let params = json!({
            "playlist_id": playlist_id,
            "start": 0,
            "nb": 2000,
            "lang": "en",
            "tab": 0,
            "tags": true,
            "header": true,
        });

        let res = self.gw_call("deezer.pagePlaylist", params).await?;
        let data = res.get("DATA");

        let title = data
            .and_then(|d| d.get("TITLE"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let creator = data
            .and_then(|d| d.get("PARENT_USERNAME"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        // SONGS holds full gateway track objects, so they deserialize straight
        // into TrackData â€” no second call to resolve IDs. Entries that come
        // back without a TRACK_TOKEN are topped up by ensure_track_token when
        // the track is actually played.
        let tracks: Vec<TrackData> = res
            .get("SONGS")
            .and_then(|s| s.get("data"))
            .and_then(|d| d.as_array())
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|t| serde_json::from_value(t.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();

        // NB_SONG comes back as a number or a string depending on the endpoint.
        let nb_tracks = data
            .and_then(|d| d.get("NB_SONG"))
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            })
            .unwrap_or(tracks.len() as u64);

        debug!("playlist {playlist_id}: {} tracks", tracks.len());

        Ok(PlaylistDetail {
            playlist_id: playlist_id.to_string(),
            title,
            creator,
            nb_tracks,
            tracks,
        })
    }

    /// Get a podcast show's name and its episodes, most recent first.
    pub async fn get_show_episodes(
        &self,
        show_id: &str,
    ) -> Result<(String, Vec<EpisodeData>), DeezerError> {
        let params = json!({
            "show_id": show_id,
            "start": 0,
            "nb": 200,
            "user_id": null,
        });

        let res = self.gw_call("deezer.pageShow", params).await?;

        let name = res
            .get("DATA")
            .and_then(|d| d.get("SHOW_NAME"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        let episodes: Vec<EpisodeData> = res
            .get("EPISODES")
            .and_then(|e| e.get("data"))
            .and_then(|d| d.as_array())
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|e| serde_json::from_value(e.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();

        debug!("show {show_id}: {} episodes", episodes.len());

        Ok((name, episodes))
    }

    /// Get the list of music genres/categories from the Deezer public API.
    pub async fn get_genres(&self) -> Result<Vec<super::models::GenreData>, DeezerError> {
        let resp: serde_json::Value = self
            .http
            .get("https://api.deezer.com/genre")
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in genres response".into()))?;

        let mut genres: Vec<super::models::GenreData> = data
            .iter()
            .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
            .collect();

        // Filter out the meta-genre "All" (id == 0) returned by Deezer.
        genres.retain(|g| g.id != 0);

        Ok(genres)
    }

    /// Get the full content of a music genre/category â€” top tracks, albums,
    /// artists, playlists from `/chart/{id}` plus radios from `/genre/{id}/radios`.
    pub async fn get_genre_detail(
        &self,
        genre_id: u64,
        name: String,
    ) -> Result<super::models::GenreDetail, DeezerError> {
        let key = format!("genre:{genre_id}");
        if let Some(detail) = self.cache_get(&key) {
            debug!(genre_id, "get_genre_detail: cache hit");
            return Ok(detail);
        }
        let detail = self.fetch_genre_detail(genre_id, name).await?;
        self.cache_put(&key, &detail);
        Ok(detail)
    }

    async fn fetch_genre_detail(
        &self,
        genre_id: u64,
        name: String,
    ) -> Result<super::models::GenreDetail, DeezerError> {
        use super::models::{AlbumData, ArtistData, GenreDetail, PlaylistData, RadioData};

        let chart_url = format!("https://api.deezer.com/chart/{}", genre_id);
        let chart: serde_json::Value = self
            .http
            .get(&chart_url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        // Tracks: extract IDs, fetch full data via gw-light for streaming metadata.
        let track_ids: Vec<String> = chart
            .pointer("/tracks/data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.get("id").and_then(|v| v.as_u64()).map(|v| v.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let tracks = if track_ids.is_empty() {
            Vec::new()
        } else {
            let refs: Vec<&str> = track_ids.iter().map(String::as_str).collect();
            self.get_tracks(&refs).await.unwrap_or_default()
        };

        // Albums: parse public API format manually (lowercase, nested artist).
        let album_entries = chart
            .pointer("/albums/data")
            .and_then(|d| d.as_array())
            .cloned()
            .unwrap_or_default();
        let albums: Vec<AlbumData> = album_entries.iter().filter_map(parse_chart_album).collect();

        // Artists: Deezer's `/chart/{id}/artists` endpoint returns the global Top
        // artists ignoring the genre filter. Derive genre-specific artists from
        // the (correctly filtered) album list, deduping by id.
        let mut artists: Vec<ArtistData> = Vec::new();
        let mut seen_artist_ids = std::collections::HashSet::new();
        for entry in &album_entries {
            let Some(art) = entry.get("artist") else {
                continue;
            };
            let Some(id) = art.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            if !seen_artist_ids.insert(id) {
                continue;
            }
            let name = art
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            artists.push(ArtistData {
                artist_id: id.to_string(),
                name,
                nb_fan: 0,
            });
        }

        // Playlists.
        let playlists: Vec<PlaylistData> = chart
            .pointer("/playlists/data")
            .and_then(|d| d.as_array())
            .map(|arr| arr.iter().filter_map(parse_chart_playlist).collect())
            .unwrap_or_default();

        // Radios for this genre (separate endpoint).
        let radios_url = format!("https://api.deezer.com/genre/{}/radios", genre_id);
        let radios_resp: serde_json::Value = self
            .http
            .get(&radios_url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;
        let radios: Vec<RadioData> = radios_resp
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|r| serde_json::from_value(r.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();

        Ok(GenreDetail {
            genre_id,
            name,
            tracks,
            albums,
            artists,
            playlists,
            radios,
        })
    }
}
