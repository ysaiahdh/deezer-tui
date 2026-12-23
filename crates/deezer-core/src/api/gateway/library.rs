use super::*;

impl DeezerClient {
    /// Get the user's favorite (loved) tracks, most recently added first.
    pub async fn get_favorites(&self) -> Result<Vec<TrackData>, DeezerError> {
        self.get_favorites_ordered(SortOrder::DateDesc).await
    }

    /// Get the user's favorite (loved) tracks in `order`.
    ///
    /// `favorite_song.getList` takes no ordering parameter and answers
    /// oldest-added first, so the order is applied in memory from the
    /// `DATE_ADD` every entry carries.
    pub async fn get_favorites_ordered(
        &self,
        order: SortOrder,
    ) -> Result<Vec<TrackData>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let params = json!({
            "user_id": session.user_id,
            "start": 0,
            "nb": 2000,
        });

        let results = self.gw_call("favorite_song.getList", params).await?;

        let data = results
            .get("data")
            .ok_or_else(|| DeezerError::Api("Missing 'data' in favorites response".into()))?;

        let mut tracks: Vec<TrackData> = serde_json::from_value(data.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse favorites: {e}")))?;
        sort::tracks_by_date(&mut tracks, order);
        Ok(tracks)
    }

    /// Get favorite artists via the public API.
    pub async fn get_favorite_artists(&self) -> Result<Vec<DisplayItem>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let url = format!(
            "https://api.deezer.com/user/{}/artists?limit=2000",
            session.user_id
        );
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in favorite artists".into()))?;

        debug!("favorite_artists: {} items", data.len());

        let items = data
            .iter()
            .map(|entry| {
                let artist_id = entry
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v.to_string());
                let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let nb_fan = entry.get("nb_fan").and_then(|v| v.as_u64()).unwrap_or(0);
                DisplayItem {
                    col1: name.to_string(),
                    col2: format_fans(nb_fan),
                    col3: String::new(),
                    col4: String::new(),
                    track: None,
                    album_id: None,
                    playlist_id: None,
                    artist_id,
                    show_id: None,
                    kind: None,
                }
            })
            .collect();

        Ok(items)
    }

    /// Get favorite albums via the public API.
    pub async fn get_favorite_albums(&self) -> Result<Vec<DisplayItem>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let url = format!(
            "https://api.deezer.com/user/{}/albums?limit=2000",
            session.user_id
        );
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in favorite albums".into()))?;

        debug!("favorite_albums: {} items", data.len());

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
                let release_date = entry
                    .get("release_date")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                DisplayItem {
                    col1: title.to_string(),
                    col2: artist.to_string(),
                    col3: release_date.to_string(),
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

    /// Raw playlist entries from the user's own profile page, via the
    /// authenticated gateway.
    ///
    /// This is deliberately not `api.deezer.com/user/{id}/playlists`: the
    /// public REST API only ever exposes playlists whose visibility is public,
    /// so every private playlist is silently absent from its response even
    /// when the request carries a valid session.
    async fn fetch_profile_playlists(&self) -> Result<Vec<serde_json::Value>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let params = json!({
            "user_id": session.user_id,
            "tab": "playlists",
            "nb": 2000,
        });

        let results = self.gw_call("deezer.pageProfile", params).await?;
        let data = results
            .get("TAB")
            .and_then(|t| t.get("playlists"))
            .and_then(|p| p.get("data"))
            .ok_or_else(|| DeezerError::Api("Missing TAB.playlists.data in profile".into()))?;

        serde_json::from_value(data.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse playlists: {e}")))
    }

    /// Get user playlists for the Playlists tab â€” public and private alike.
    pub async fn get_playlists(&self) -> Result<Vec<DisplayItem>, DeezerError> {
        let items: Vec<DisplayItem> = self
            .fetch_profile_playlists()
            .await?
            .into_iter()
            .filter_map(|v| serde_json::from_value::<PlaylistData>(v).ok())
            .map(|pl| DisplayItem::from_playlist(&pl))
            .collect();

        debug!("favorite_playlists: {} items", items.len());
        Ok(items)
    }

    /// Get listening history (recently played tracks), most recent first.
    pub async fn get_listening_history(&self) -> Result<Vec<TrackData>, DeezerError> {
        // Try the dedicated history endpoint first. This returns rows that
        // include a TS / DATE field per play, ordered most-recent first.
        let params = json!({ "nb": 200 });
        if let Ok(res) = self.gw_call("user.getSongsHistory", params).await {
            if let Some(tracks) = extract_history_tracks(&res) {
                return Ok(tracks);
            }
            debug!(
                "user.getSongsHistory unexpected shape: keys={:?}",
                res.as_object().map(|o| o.keys().collect::<Vec<_>>())
            );
        }

        // Fallback: profile page listening_history tab (data grouped by day).
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;
        let params = json!({
            "user_id": session.user_id,
            "tab": "listening_history",
            "nb": 200,
        });
        if let Ok(res) = self.gw_call("deezer.pageProfile", params).await {
            if let Some(tab) = res.get("TAB").and_then(|t| t.get("listening_history")) {
                if let Some(tracks) = extract_history_tracks(tab) {
                    return Ok(tracks);
                }
                debug!(
                    "pageProfile listening_history tab keys={:?}",
                    tab.as_object().map(|o| o.keys().collect::<Vec<_>>())
                );
            }
        }

        debug!("History endpoints exhausted, falling back to favorites");
        self.get_favorites().await
    }

    /// Get followed users/profiles via the public API.
    pub async fn get_following(&self) -> Result<Vec<DisplayItem>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let url = format!(
            "https://api.deezer.com/user/{}/followings?limit=2000",
            session.user_id
        );
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in following".into()))?;

        debug!("following: {} items", data.len());

        let items = data
            .iter()
            .map(|entry| {
                let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("");
                DisplayItem {
                    col1: name.to_string(),
                    col2: String::new(),
                    col3: String::new(),
                    col4: String::new(),
                    track: None,
                    album_id: None,
                    playlist_id: None,
                    artist_id: None,
                    show_id: None,
                    kind: None,
                }
            })
            .collect();

        Ok(items)
    }

    /// Add a track to the user's favorites.
    pub async fn add_favorite(&self, song_id: &str) -> Result<(), DeezerError> {
        let params = json!({ "SNG_ID": song_id });
        self.gw_call_void("favorite_song.add", params).await
    }

    /// Remove a track from the user's favorites.
    pub async fn remove_favorite(&self, song_id: &str) -> Result<(), DeezerError> {
        let params = json!({ "SNG_ID": song_id });
        self.gw_call_void("favorite_song.remove", params).await
    }

    /// Add an artist to the user's favorites.
    pub async fn add_favorite_artist(&self, artist_id: &str) -> Result<(), DeezerError> {
        let id = parse_id(artist_id);
        let params = json!({ "ART_ID": id });
        self.gw_call_void("artist.addFavorite", params).await
    }

    /// Remove an artist from the user's favorites.
    pub async fn remove_favorite_artist(&self, artist_id: &str) -> Result<(), DeezerError> {
        let id = parse_id(artist_id);
        let params = json!({ "ART_ID": id });
        self.gw_call_void("artist.deleteFavorite", params).await
    }

    /// Add an album to the user's favorites.
    pub async fn add_favorite_album(&self, album_id: &str) -> Result<(), DeezerError> {
        let id = parse_id(album_id);
        let params = json!({ "ALB_ID": id });
        self.gw_call_void("favorite_album.add", params).await
    }

    /// Remove an album from the user's favorites.
    pub async fn remove_favorite_album(&self, album_id: &str) -> Result<(), DeezerError> {
        let id = parse_id(album_id);
        let params = json!({ "ALB_ID": id });
        self.gw_call_void("favorite_album.remove", params).await
    }

    /// Add tracks to a playlist.
    pub async fn add_to_playlist(
        &self,
        playlist_id: &str,
        song_ids: &[&str],
    ) -> Result<(), DeezerError> {
        let songs: Vec<serde_json::Value> = song_ids.iter().map(|id| json!([id, 0])).collect();
        let params = json!({
            "playlist_id": playlist_id,
            "songs": songs,
        });
        match self.gw_call_void("playlist.addSongs", params).await {
            Ok(()) => Ok(()),
            Err(DeezerError::Api(msg)) => {
                let lower = msg.to_lowercase();
                if lower.contains("already") || lower.contains("duplicate") {
                    Err(DeezerError::TrackAlreadyInPlaylist)
                } else {
                    Err(DeezerError::Api(msg))
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Remove tracks from a playlist.
    pub async fn remove_from_playlist(
        &self,
        playlist_id: &str,
        song_ids: &[&str],
    ) -> Result<(), DeezerError> {
        let songs: Vec<serde_json::Value> = song_ids.iter().map(|id| json!([id, 0])).collect();
        let params = json!({
            "playlist_id": playlist_id,
            "songs": songs,
        });
        self.gw_call_void("playlist.deleteSongs", params).await
    }

    /// Mark a track as disliked (don't recommend).
    pub async fn dislike_track(&self, song_id: &str) -> Result<(), DeezerError> {
        let params = json!({ "SNG_ID": song_id });
        self.gw_call_void("song.dislike", params).await
    }

    /// Create a new (empty) personal playlist. Returns the new playlist's ID.
    pub async fn create_playlist(&self, title: &str) -> Result<String, DeezerError> {
        let params = json!({
            "title": title,
            "status": 0,
            "description": "",
            "songs": [],
        });
        let results = self.gw_call("playlist.create", params).await?;
        // Deezer returns the new playlist_id either as a bare value or wrapped.
        let pid = match &results {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => n.as_u64().map(|x| x.to_string()),
            serde_json::Value::Object(_) => results
                .get("PLAYLIST_ID")
                .or_else(|| results.get("playlist_id"))
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.as_u64().map(|n| n.to_string()))
                }),
            _ => None,
        };
        pid.ok_or_else(|| DeezerError::Api("Missing playlist_id in create response".into()))
    }

    /// Rename an existing playlist.
    pub async fn rename_playlist(
        &self,
        playlist_id: &str,
        new_title: &str,
    ) -> Result<(), DeezerError> {
        let params = json!({
            "playlist_id": playlist_id,
            "title": new_title,
        });
        self.gw_call_void("playlist.update", params).await
    }

    /// Delete a playlist owned by the current user.
    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<(), DeezerError> {
        let params = json!({ "playlist_id": playlist_id });
        self.gw_call_void("playlist.delete", params).await
    }

    /// Get user playlists as raw PlaylistData (for playlist picker).
    pub async fn get_user_playlists_raw(&self) -> Result<Vec<PlaylistData>, DeezerError> {
        let owner_id = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?
            .user_id
            .to_string();

        let all = self.fetch_profile_playlists().await?;

        let writable: Vec<PlaylistData> = all
            .into_iter()
            .filter_map(|v| {
                let parent_id = v.get("PARENT_USER_ID").and_then(|x| {
                    x.as_str()
                        .map(str::to_string)
                        .or_else(|| x.as_u64().map(|n| n.to_string()))
                });
                let status = v
                    .get("STATUS")
                    .and_then(|x| {
                        x.as_u64()
                            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                    })
                    .unwrap_or(0);
                let ptype = v.get("TYPE").and_then(|x| x.as_str()).unwrap_or("");
                let is_owner = parent_id.as_deref() == Some(owner_id.as_str());
                let is_collaborative = status == 2;

                // Skip "loved tracks" pseudo-playlist (managed via favorites, not addSongs).
                if ptype.eq_ignore_ascii_case("loved") {
                    return None;
                }
                if !is_owner && !is_collaborative {
                    return None;
                }

                let mut pl: PlaylistData = serde_json::from_value(v).ok()?;
                pl.collaborative = is_collaborative;
                Some(pl)
            })
            .collect();

        debug!("user_playlists (writable): {} items", writable.len());
        Ok(writable)
    }
}
