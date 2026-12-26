use super::*;

impl Daemon {
    pub(super) fn start_mix(&mut self, track_id: String) {
        self.status_msg = Some(t().status_loading_mix.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_smart_radio(&track_id).await {
                Ok(tracks) => {
                    let _ = tx.send(AsyncResult::MixReady(tracks));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::MixError(e.to_string()));
                }
            }
        });
    }

    /// Fetch a mix inspired by a track that is already playing, to fill the
    /// queue behind it (see `AsyncResult::SeededMixReady`).
    pub(super) fn start_seeded_mix(&mut self, seed_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_smart_radio(&seed_id).await {
                Ok(tracks) => {
                    let _ = tx.send(AsyncResult::SeededMixReady { seed_id, tracks });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::MixError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_flow(&mut self) {
        self.status_msg = Some(t().status_loading_flow.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_flow().await {
                Ok(tracks) => {
                    let _ = tx.send(AsyncResult::FlowReady(tracks));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FlowError(e.to_string()));
                }
            }
        });
    }

    /// Quality actually used for a track, honouring low-data mode: cap at MP3
    /// 128 and drop the prebuffer so less is buffered on constrained links.
    fn effective_quality(&self) -> AudioQuality {
        if self.config.low_data && self.config.quality != AudioQuality::Mp3_128 {
            AudioQuality::Mp3_128
        } else {
            self.config.quality
        }
    }

    /// Prebuffer size for a download: smaller in low-data mode.
    fn effective_prebuffer_bytes(&self) -> usize {
        if self.config.low_data {
            self.config.prebuffer_bytes.min(64 * 1024)
        } else {
            self.config.prebuffer_bytes
        }
    }

    pub(super) fn start_play_track(&mut self, track: TrackData) {
        // Already queued in the engine (gapless): switch to it there instead
        // of fetching it again. Only the bookkeeping of a track start is left.
        if let Some(engine) = self.engine.as_mut() {
            if engine.queued_track_id() == Some(track.track_id.as_str()) {
                engine.play_queued();
                self.track_generation += 1;
                self.listen_logged_for = None;
                self.stats_logged_for = None;
                self.consecutive_skip_count = 0;
                self.status_msg = None;
                info!(gen = self.track_generation, track_id = %track.track_id, title = %track.title, "start_play_track: switched to queued track");
                return;
            }
            engine.cancel_queued();
        }

        if self.is_offline {
            // Only `Command::PlayFromOffline*` used to reach the on-disk copy,
            // so `next`, `previous` and the end-of-track auto-advance all died
            // here even when the track was downloaded (issue #27).
            if self.offline_index.has_track(&track.track_id) {
                self.start_play_offline_track(track);
                return;
            }
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        // Podcast episodes streamed from the show's own host are not encrypted,
        // so they need neither the master key nor the media API.
        let direct_url = track.direct_stream_url().map(str::to_string);
        let master_key = self.master_key;
        if master_key.is_none() && direct_url.is_none() {
            self.status_msg = Some(t().status_player_not_ready.into());
            return;
        }

        // Increment generation so any in-flight fetch for a previous track is ignored
        self.track_generation += 1;
        let generation = self.track_generation;
        self.listen_logged_for = None;
        self.stats_logged_for = None;

        info!(
            gen = generation,
            track_id = %track.track_id,
            title = %track.title,
            has_token = track.has_track_token(),
            "start_play_track: begin"
        );

        if let Ok(mut state) = self.player_state.lock() {
            state.status = PlaybackStatus::Loading;
            state.current_track = Some(track.clone());
            state.duration_secs = track.duration_secs();
            state.position_secs = 0;
        }

        self.status_msg = Some(t().loading.into());

        let quality = self.effective_quality();

        // Whatever was prefetched is only useful if it is this very track;
        // otherwise dropping it cancels its download.
        if let Some(prefetch) = self.prefetch.take() {
            if prefetch.track_id == track.track_id && prefetch.quality == quality {
                if let Some((reader, track, quality)) = prefetch.ready {
                    info!(gen = generation, track_id = %track.track_id, "start_play_track: using prefetched stream");
                    let _ = self.async_tx.send(AsyncResult::TrackReady {
                        audio_data: reader.into(),
                        track,
                        quality,
                        generation,
                    });
                    return;
                }
            }
        }

        let client = Arc::clone(&self.client);
        let cdn_http = self.cdn_http.clone();
        let tx = self.async_tx.clone();
        let not_ready_msg = t().status_player_not_ready;
        let prebuffer_bytes = self.effective_prebuffer_bytes();
        let backoff_max = self.config.cdn_backoff_secs;

        tokio::spawn(async move {
            let start = Instant::now();

            // Externally hosted episode: fetch the audio as-is and skip the
            // token / media API / decryption chain entirely.
            if let Some(url) = direct_url {
                match deezer_core::player::stream::download_direct(&url, &cdn_http).await {
                    Ok(audio_data) => {
                        info!(
                            gen = generation,
                            track_id = %track.track_id,
                            bytes = audio_data.len(),
                            total_ms = start.elapsed().as_millis(),
                            "fetch_task: direct stream download OK"
                        );
                        let _ = tx.send(AsyncResult::TrackReady {
                            audio_data: audio_data.into(),
                            track,
                            quality,
                            generation,
                        });
                    }
                    Err(e) => {
                        warn!(gen = generation, track_id = %track.track_id, err = %e, "fetch_task: direct stream download FAILED");
                        let _ = tx.send(AsyncResult::TrackFetchError {
                            err: e.to_string(),
                            generation,
                        });
                    }
                }
                return;
            }

            match fetch_stream(
                client,
                cdn_http,
                track,
                quality,
                prebuffer_bytes,
                backoff_max,
                master_key,
                generation,
                not_ready_msg,
            )
            .await
            {
                Ok((reader, track, quality)) => {
                    let _ = tx.send(AsyncResult::TrackReady {
                        audio_data: reader.into(),
                        track,
                        quality,
                        generation,
                    });
                }
                Err(err) => {
                    let _ = tx.send(AsyncResult::TrackFetchError { err, generation });
                }
            }
        });
    }

    /// The track `play_next` would move to, without moving the queue. `None`
    /// when the next step is not a plain queue move (repeat-one, end of a
    /// Flow/Mood batch, reshuffle, end of queue).
    pub(super) fn peek_next_track(&self) -> Option<TrackData> {
        let state = self.player_state.lock().ok()?;
        if state.repeat == RepeatMode::Track {
            return None;
        }
        let idx = if state.shuffle {
            if self.shuffle_order.len() != state.queue.len() {
                return None;
            }
            *self.shuffle_order.get(self.shuffle_pos + 1)?
        } else if state.queue_index + 1 < state.queue.len() {
            state.queue_index + 1
        } else if state.repeat == RepeatMode::Queue
            && !self.flow_active
            && self.active_mood.is_none()
        {
            0
        } else {
            return None;
        };
        state.queue.get(idx).cloned()
    }

    /// Fetch the next track as soon as the current one is buffered far enough
    /// ahead (it streams to a cache file, not RAM), so it is queued for a
    /// gapless start long before it is needed. Until then the current download
    /// keeps the whole link.
    pub(super) fn maybe_prefetch_next(&mut self) {
        if self.is_offline {
            return;
        }
        // Sleep timer in EndOfTrack mode stops at the current track's end:
        // no need to prefetch (and download) what would never play.
        if self.config.sleep_timer == Some(SleepTimerMode::EndOfTrack) {
            return;
        }
        let Some(master_key) = self.master_key else {
            return;
        };
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        // Drop a prefetch that is no longer for the upcoming track (queue
        // edited, shuffle/repeat toggled, quality changed): dropping the
        // stream cancels its download.
        let next_id = self.peek_next_track().map(|t| t.track_id);
        let quality = self.effective_quality();
        if self.prefetch.as_ref().is_some_and(|p| {
            next_id.as_deref() != Some(p.track_id.as_str()) || p.quality != quality
        }) {
            info!("maybe_prefetch_next: next track changed, dropping prefetch");
            self.prefetch = None;
        }
        {
            let state = self.player_state.lock().unwrap();
            if state.status != PlaybackStatus::Playing {
                return;
            }
            // Prefetch trigger: start when ~75% of the track is buffered, or
            // in its last 20 seconds (whichever comes first), so the next
            // track downloads while the current one still plays.
            if let Some(progress) = engine.stream_progress() {
                let duration = state.duration_secs as f64;
                let buffered_secs = progress * duration;
                let crossfade = self.config.crossfade_secs.clamp(0.0, 12.0) as f64;
                // Start ahead of the crossfade (plus a small lead) so the next
                // source is decoded and queued before the fade begins.
                let crossfade_lead = crossfade + 5.0;
                let trigger = buffered_secs >= duration * 0.75
                    || (duration > 20.0 && state.position_secs as f64 >= duration - 20.0)
                    || (crossfade > 0.0
                        && duration > crossfade_lead
                        && state.position_secs as f64 >= duration - crossfade_lead);
                if !trigger {
                    return;
                }
            }
        }
        let Some(next) = self.peek_next_track() else {
            return;
        };
        if self
            .prefetch
            .as_ref()
            .is_some_and(|p| p.track_id == next.track_id && p.quality == quality)
            || engine.queued_track_id() == Some(next.track_id.as_str())
        {
            return;
        }
        // Podcast episodes from their own host download whole anyway.
        if next.direct_stream_url().is_some() {
            return;
        }

        info!(track_id = %next.track_id, title = %next.title, "maybe_prefetch_next: fetching next track");
        self.prefetch = Some(Prefetch {
            track_id: next.track_id.clone(),
            quality,
            ready: None,
        });
        let client = Arc::clone(&self.client);
        let cdn_http = self.cdn_http.clone();
        let tx = self.async_tx.clone();
        let generation = self.track_generation;
        let not_ready_msg = t().status_player_not_ready;
        let prebuffer_bytes = self.effective_prebuffer_bytes();
        let backoff_max = self.config.cdn_backoff_secs;
        tokio::spawn(async move {
            let track_id = next.track_id.clone();
            let result = fetch_stream(
                client,
                cdn_http,
                next,
                quality,
                prebuffer_bytes,
                backoff_max,
                Some(master_key),
                generation,
                not_ready_msg,
            )
            .await;
            let _ = tx.send(AsyncResult::Prefetched { track_id, result });
        });
    }

    /// Hand a prefetched next track to the engine, queued behind the current
    /// one so it starts on the exact sample the current one ends.
    pub(super) fn maybe_queue_gapless(&mut self) {
        if self.prefetch.as_ref().is_none_or(|p| p.ready.is_none()) {
            return;
        }
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        if engine.queued_track_id().is_some() || engine.is_finished() {
            return;
        }
        let status = self.player_state.lock().unwrap().status;
        if status != PlaybackStatus::Playing && status != PlaybackStatus::Paused {
            return;
        }
        let Some(next) = self.peek_next_track() else {
            return;
        };
        let quality = self.effective_quality();
        let Some(Prefetch {
            ready: Some((reader, track, actual_quality)),
            ..
        }) = self
            .prefetch
            .take_if(|p| p.track_id == next.track_id && p.quality == quality)
        else {
            return;
        };
        if let Some(engine) = self.engine.as_mut() {
            match engine.queue_next(reader, &track, actual_quality) {
                Ok(()) => {
                    info!(track_id = %track.track_id, "maybe_queue_gapless: next track queued")
                }
                // The track is fetched again normally when its turn comes.
                Err(e) => {
                    warn!(track_id = %track.track_id, err = %e, "maybe_queue_gapless: queueing failed")
                }
            }
        }
    }

    /// Build a fresh shuffle cycle over `queue_len` tracks, starting at `start`
    /// so the track playing right now isn't immediately replayed.
    ///
    /// Fisher-Yates seeded the same way as the rest of the daemon's randomness
    /// (hashed `Instant`) — the project has no `rand` dependency and this is
    /// picking a play order, not anything that needs a real CSPRNG.
    pub(super) fn rebuild_shuffle_order(&mut self, queue_len: usize, start: usize) {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        Instant::now().hash(&mut hasher);
        self.shuffle_order = shuffled_indices(queue_len, start, hasher.finish());
        self.shuffle_pos = 0;
    }

    /// Keep `shuffle_order` consistent with a queue that changed under it.
    ///
    /// A queue that grew (Flow/Mood continuation, "add to queue") keeps its
    /// cycle and gets the new tracks appended, so continuation doesn't restart
    /// the shuffle. Anything else — replaced, shrunk, or never built — starts a
    /// fresh cycle from the current track.
    pub(super) fn sync_shuffle_order(&mut self, queue_len: usize, current: usize) {
        if queue_len == 0 {
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
            return;
        }
        if self.shuffle_order.len() == queue_len {
            return;
        }
        if queue_len > self.shuffle_order.len() && !self.shuffle_order.is_empty() {
            self.shuffle_order
                .extend(self.shuffle_order.len()..queue_len);
            return;
        }
        self.rebuild_shuffle_order(queue_len, current);
    }

    pub(super) fn play_next(&mut self) {
        let status = self.player_state.lock().unwrap().status;
        let was_paused = status == PlaybackStatus::Paused;
        let queue_info = {
            let state = self.player_state.lock().unwrap();
            (
                state.queue.len(),
                state.queue_index,
                state.shuffle,
                state.repeat,
            )
        };
        info!(
            status = ?status,
            queue_len = queue_info.0,
            queue_index = queue_info.1,
            shuffle = queue_info.2,
            repeat = ?queue_info.3,
            "play_next called"
        );

        let (queue_len, current, shuffle, repeat) = queue_info;
        if queue_len == 0 {
            info!("play_next: queue is empty, returning");
            return;
        }

        // Shuffle walks a precomputed cycle, and the bookkeeping needs `&mut
        // self`, so resolve it before taking the state lock.
        let mut shuffled_next = None;
        if shuffle {
            self.sync_shuffle_order(queue_len, current);
            let pos = self.shuffle_pos + 1;
            if pos < self.shuffle_order.len() {
                self.shuffle_pos = pos;
                shuffled_next = Some(self.shuffle_order[pos]);
            } else {
                // Every track in the queue has played once this cycle.
                if self.flow_active {
                    self.player_state.lock().unwrap().status = PlaybackStatus::Loading;
                    info!("play_next: end of shuffled Flow queue, fetching more tracks");
                    self.start_flow();
                    return;
                }
                if let Some(mood) = self.active_mood.clone() {
                    self.player_state.lock().unwrap().status = PlaybackStatus::Loading;
                    info!("play_next: end of shuffled Mood queue, fetching more tracks");
                    self.start_play_mood(mood, true);
                    return;
                }
                if repeat == RepeatMode::Queue {
                    // Repeat all under shuffle: reshuffle and run the whole
                    // queue again in a new random order.
                    info!("play_next: shuffle cycle complete, reshuffling for repeat-all");
                    self.rebuild_shuffle_order(queue_len, current);
                    // rebuild_shuffle_order parks the current track at 0, so the
                    // next track of the new cycle is at 1 (unless the queue holds
                    // a single track, which just replays).
                    self.shuffle_pos = if self.shuffle_order.len() > 1 { 1 } else { 0 };
                    shuffled_next = self.shuffle_order.get(self.shuffle_pos).copied();
                } else {
                    // Shuffle exhausted with no repeat — stop here.
                    info!("play_next: shuffle cycle complete, no repeat");
                    if was_paused {
                        self.resume_playback();
                    }
                    return;
                }
            }
        }

        let next_track = {
            let mut state = self.player_state.lock().unwrap();

            let next_idx = if let Some(idx) = shuffled_next {
                idx
            } else {
                let next = state.queue_index + 1;
                if next >= state.queue.len() {
                    if self.flow_active {
                        // Flow mode — fetch more tracks to continue playback.
                        // Mark as Loading so on_tick's auto-advance (which fires on
                        // every tick while status == Playing and the engine is
                        // finished) doesn't re-enter here and fire duplicate Flow
                        // fetches while this one is still in flight.
                        state.status = PlaybackStatus::Loading;
                        drop(state);
                        info!("play_next: end of Flow queue, fetching more tracks");
                        self.start_flow();
                        return;
                    }
                    if let Some(mood) = self.active_mood.clone() {
                        // Mood mode — same continuation dance as Flow above.
                        state.status = PlaybackStatus::Loading;
                        drop(state);
                        info!("play_next: end of Mood queue, fetching more tracks");
                        self.start_play_mood(mood, true);
                        return;
                    }
                    match state.repeat {
                        RepeatMode::Queue => 0,
                        _ => {
                            // End of queue, no repeat — resume current track if paused
                            if was_paused {
                                drop(state);
                                self.resume_playback();
                            }
                            return;
                        }
                    }
                } else {
                    next
                }
            };

            state.queue_index = next_idx;
            state.queue.get(next_idx).cloned()
        };

        // Offline, the queue can hold tracks that were never downloaded: step
        // over them instead of stopping on the first miss.
        let next_track = match next_track {
            Some(track) if self.is_offline && !self.offline_index.has_track(&track.track_id) => {
                let found = self.advance_to_downloaded();
                if found.is_none() {
                    info!("play_next: offline, no downloaded track left in the queue");
                    self.status_msg = Some(t().status_no_offline_track.into());
                    if let Ok(mut state) = self.player_state.lock() {
                        state.status = PlaybackStatus::Stopped;
                    }
                }
                found
            }
            other => other,
        };

        if let Some(ref track) = next_track {
            info!(track_id = %track.track_id, title = %track.title, "play_next: advancing to track");
            self.start_play_track(track.clone());
        } else if !self.is_offline {
            warn!("play_next: next_track is None (queue_index out of bounds?)");
        }
    }

    /// Walk forward from the current queue position to the first track that is
    /// available on disk, and leave the queue pointing at it.
    ///
    /// Used while offline, where a queue built from an online playlist holds
    /// tracks that were never downloaded. The queue is only moved once a
    /// downloaded track is found, so a fruitless scan leaves the state alone.
    pub(super) fn advance_to_downloaded(&mut self) -> Option<TrackData> {
        let (queue, queue_index, shuffle, repeat_queue) = {
            let state = self.player_state.lock().unwrap();
            (
                state.queue.clone(),
                state.queue_index,
                state.shuffle,
                state.repeat == RepeatMode::Queue,
            )
        };

        let candidates = forward_candidates(
            queue.len(),
            queue_index,
            &self.shuffle_order,
            self.shuffle_pos,
            shuffle,
            repeat_queue,
        );

        for (pos, idx) in candidates {
            let Some(track) = queue.get(idx) else {
                continue;
            };
            if self.offline_index.has_track(&track.track_id) {
                self.shuffle_pos = pos;
                self.player_state.lock().unwrap().queue_index = idx;
                return Some(track.clone());
            }
        }
        None
    }

    pub(super) fn play_prev(&mut self) {
        let was_paused = self.player_state.lock().unwrap().status == PlaybackStatus::Paused;

        let (queue_len, current, shuffle) = {
            let state = self.player_state.lock().unwrap();
            (state.queue.len(), state.queue_index, state.shuffle)
        };
        if queue_len == 0 {
            return;
        }

        // Under shuffle, "previous" walks back through the cycle that was
        // actually played, not to queue_index - 1 which is a track the user
        // most likely never heard.
        let mut shuffled_prev = None;
        if shuffle {
            self.sync_shuffle_order(queue_len, current);
            if self.shuffle_pos > 0 {
                self.shuffle_pos -= 1;
                shuffled_prev = self.shuffle_order.get(self.shuffle_pos).copied();
            } else {
                // At the start of the cycle — nothing played before it.
                if was_paused {
                    self.resume_playback();
                }
                return;
            }
        }

        let prev_track = {
            let mut state = self.player_state.lock().unwrap();

            let prev_idx = if let Some(idx) = shuffled_prev {
                idx
            } else if state.queue_index == 0 {
                match state.repeat {
                    RepeatMode::Queue => state.queue.len() - 1,
                    _ => {
                        // Already at start — resume current track if paused
                        if was_paused {
                            drop(state);
                            self.resume_playback();
                        }
                        return;
                    }
                }
            } else {
                state.queue_index - 1
            };

            state.queue_index = prev_idx;
            state.queue.get(prev_idx).cloned()
        };

        if let Some(track) = prev_track {
            self.start_play_track(track);
        }
    }

    /// Resume playback from pause.
    pub(super) fn resume_playback(&mut self) {
        if let Some(ref engine) = self.engine {
            engine.resume();
        }
    }

    pub(super) fn seek_absolute(&mut self, target_secs: u64) {
        let current = self.player_state.lock().unwrap().position_secs;
        self.seek_relative(target_secs as i64 - current as i64);
    }

    pub(super) fn seek_relative(&mut self, delta_secs: i64) {
        let Some(ref engine) = self.engine else {
            return;
        };
        let (current_pos, duration) = {
            let state = self.player_state.lock().unwrap();
            if state.status != PlaybackStatus::Playing && state.status != PlaybackStatus::Paused {
                return;
            }
            (state.position_secs, state.duration_secs)
        };

        let mut new_pos = (current_pos as i64 + delta_secs).clamp(0, duration as i64) as u64;

        // The decoder reaches a forward target by reading up to it, and the
        // seek blocks this loop until it is done: on a track still streaming,
        // stay within what has already downloaded.
        if let Some(progress) = engine.stream_progress() {
            let reachable =
                ((duration as f64 * progress) as u64).saturating_sub(SEEK_SAFETY_MARGIN_SECS);
            if new_pos > reachable && new_pos > current_pos {
                new_pos = reachable.max(current_pos);
                self.status_msg = Some(t().status_seek_buffering.into());
            }
        }
        if new_pos == current_pos {
            return;
        }

        if engine.try_seek(Duration::from_secs(new_pos)).is_ok() {
            self.player_state.lock().unwrap().position_secs = new_pos;
        }
    }

    /// Sleep-timer logic: fade-out over the last 10 s before stopping.
    /// Called every tick; starts the ramp when <= 10 s remain (countdown) or
    /// when the track is within 10 s of its end (EndOfTrack mode).
    pub(super) fn update_sleep_timer(&mut self) {
        let state = match self.player_state.lock() {
            Ok(s) => s,
            Err(_) => return,
        };

        // No track playing: drop fade bookkeeping. A countdown whose deadline
        // already passed is disarmed so a late track start cannot instantly
        // stop playback.
        let Some(_current_track) = &state.current_track else {
            if let Some(deadline) = self.sleep_timer_deadline {
                if Instant::now() >= deadline {
                    self.sleep_timer_deadline = None;
                }
            }
            self.sleep_fade_active = false;
            return;
        };

        match self.config.sleep_timer {
            None => {
                self.sleep_timer_deadline = None;
                self.sleep_fade_active = false;
            }
            Some(SleepTimerMode::EndOfTrack) => {
                let dur = state.duration_secs;
                let pos = state.position_secs;
                let near_end = dur > 0 && pos >= dur.saturating_sub(10);
                if near_end && state.status == PlaybackStatus::Playing {
                    if !self.sleep_fade_active {
                        self.sleep_fade_active = true;
                        // No crossfade/auto-advance while fading out.
                        if let Some(engine) = self.engine.as_mut() {
                            engine.cancel_queued();
                            engine.start_sleep_fade(((dur - pos) as f32).min(10.0));
                        }
                    }
                } else if !near_end || state.status != PlaybackStatus::Playing {
                    // Track restarted or paused elsewhere: reset the ramp.
                    self.sleep_fade_active = false;
                }
            }
            Some(SleepTimerMode::Countdown { .. }) => {
                let remaining = self
                    .sleep_timer_deadline
                    .map(|d| d.duration_since(Instant::now()).as_secs())
                    .unwrap_or(0);
                if remaining == 0 {
                    // Stop now. The ramp has already run over the last
                    // 10 s (or over whatever is left if ticks were missed).
                    drop(state);
                    if !self.sleep_fade_active {
                        self.sleep_fade_active = true;
                        if let Some(engine) = self.engine.as_mut() {
                            engine.start_sleep_fade(remaining as f32);
                        }
                    }
                    self.stop_playback();
                    return;
                }
                if remaining <= 10 && !self.sleep_fade_active {
                    self.sleep_fade_active = true;
                    let ramp = remaining.min(10) as f32;
                    if let Some(engine) = self.engine.as_mut() {
                        engine.start_sleep_fade(ramp);
                    }
                } else if remaining > 10 {
                    self.sleep_fade_active = false;
                }
            }
        }
    }

    /// Hard stop used by the sleep timer once the fade-out has finished.
    fn stop_playback(&mut self) {
        // Drop any in-flight prefetch so its download is cancelled.
        self.prefetch = None;
        if let Some(engine) = self.engine.as_mut() {
            engine.stop();
        } else {
            if let Ok(mut state) = self.player_state.lock() {
                state.status = PlaybackStatus::Stopped;
                state.current_track = None;
                state.position_secs = 0;
                state.duration_secs = 0;
            }
        }
    }

    pub(super) fn on_tick(&mut self) {
        // Sleep timer: fade-out before stopping (countdown or end-of-track).
        self.update_sleep_timer();

        // Advance crossfades / clean up finished outgoing sinks before
        // checking whether a transition has started.
        if let Some(engine) = self.engine.as_mut() {
            engine.on_tick();
        }
        // The queued track took over without a gap: move the queue along.
        // play_next lands on that track, which start_play_track recognizes.
        if self
            .engine
            .as_ref()
            .is_some_and(|engine| engine.queued_has_started())
        {
            info!("on_tick: gapless transition");
            self.play_next();
        }

        // A queued track that is no longer next (queue edited, shuffle or
        // repeat toggled) is dropped before it can start.
        let next_id = self.peek_next_track().map(|t| t.track_id);
        if let Some(engine) = self.engine.as_mut() {
            if engine
                .queued_track_id()
                .is_some_and(|id| next_id.as_deref() != Some(id))
            {
                info!("on_tick: queued track is no longer next, dropping it");
                engine.cancel_queued();
            }
        }

        // Update playback position from what the sink has actually played
        if let (Some(engine), Ok(mut state)) = (self.engine.as_ref(), self.player_state.lock()) {
            if state.status == PlaybackStatus::Playing {
                state.position_secs = engine.position().as_secs();
                if state.duration_secs > 0 && state.position_secs >= state.duration_secs {
                    state.position_secs = state.duration_secs;
                }
            }
        }

        // Report play to Deezer once per track after ~30s — needed for the
        // track to show up under Favorites > Recently Played.
        self.maybe_log_listen();

        // Mini Wrapped: log the listening session locally once per track after
        // 30 s or 50 % of its duration (whichever comes first).
        if let Ok(state) = self.player_state.lock() {
            if state.status == PlaybackStatus::Playing {
                let pos = state.position_secs;
                let dur = state.duration_secs;
                let track = state.current_track.clone();
                if let Some(t) = &track {
                    let threshold = dur / 2;
                    if dur > 0
                        && (pos >= 30 || pos >= threshold)
                        && self
                            .stats_logged_for
                            .as_ref()
                            .is_none_or(|id| id != &t.track_id)
                    {
                        let listened = pos.min(dur);
                        self.stats_logged_for = Some(t.track_id.clone());
                        debug!(
                            track_id = %t.track_id,
                            listened_secs = listened,
                            "stats: recording local listening"
                        );
                        self.stats_log.record_play(t, listened);
                        self.stats_dirty.set(true);
                    }
                }
            }
        }

        self.maybe_prefetch_next();
        self.maybe_queue_gapless();

        // FFT visualizer: compute magnitudes periodically only when enabled.
        // When disabled, no samples are extracted and CPU stays at zero.
        if self.visualizer_enabled {
            let playing = self
                .player_state
                .lock()
                .ok()
                .is_some_and(|s| s.status == PlaybackStatus::Playing);
            if playing {
                if let Some(engine) = self.engine.as_mut() {
                    if let Some(mags) = engine.fft_magnitudes(64) {
                        self.fft_magnitudes = mags;
                    }
                }
            }
        }

        // A streamed track that lost its connection ends early: report it, and
        // finish it from the downloaded copy if there is one.
        let stream_err = self
            .engine
            .as_mut()
            .filter(|engine| engine.is_finished())
            .and_then(|engine| engine.take_stream_error());
        if let Some(err) = stream_err {
            warn!(err = %err, "on_tick: stream failed mid-track");
            let local = self
                .player_state
                .lock()
                .ok()
                .and_then(|state| state.current_track.clone())
                .filter(|track| self.offline_index.has_track(&track.track_id));
            if let Some(track) = local {
                info!(track_id = %track.track_id, "on_tick: falling back to the downloaded copy");
                self.start_play_offline_track(track);
                return;
            }
            self.status_msg = Some(t().fmt_error(t().status_track_error, &err));
        }

        // Auto-advance when track finishes
        if let Some(ref engine) = self.engine {
            let status = self.player_state.lock().unwrap().status;
            if status == PlaybackStatus::Playing {
                let pos = self.player_state.lock().unwrap().position_secs;
                let dur = self.player_state.lock().unwrap().duration_secs;
                let track_ended = dur > 0 && pos >= dur;
                if self.config.sleep_timer == Some(SleepTimerMode::EndOfTrack) {
                    // Stop instead of advancing. Covers both the finished sink
                    // and a queued source still buffered after the track ended.
                    if engine.is_finished() || track_ended {
                        self.stop_playback();
                    }
                } else if engine.is_finished() {
                    let repeat = self.player_state.lock().unwrap().repeat;
                    if repeat == RepeatMode::Track {
                        let track = self.player_state.lock().unwrap().current_track.clone();
                        if let Some(track) = track {
                            self.start_play_track(track);
                        }
                    } else {
                        self.play_next();
                    }
                }
            }
        }
    }

    /// Emit MPRIS `PropertiesChanged` for any player state that changed since
    /// the last refresh, so desktop now-playing widgets stay in sync. No-op if
    /// the MPRIS server failed to register (e.g. no D-Bus session).
    #[cfg(target_os = "linux")]
    pub(super) async fn mpris_refresh(&mut self) {
        // Take the server out so we can mutate `self.mpris_last` without an
        // aliasing borrow; put it back afterwards.
        let Some(server) = self.mpris.take() else {
            return;
        };
        let (current, props) = {
            let state = match self.player_state.lock() {
                Ok(s) => s,
                Err(_) => {
                    self.mpris = Some(server);
                    return;
                }
            };
            let current = crate::mpris::MprisSnapshot::capture(&state);
            let props = current.changed_properties(&self.mpris_last, &state);
            (current, props)
        };
        if !props.is_empty() {
            self.mpris_last = current;
            if let Err(e) = server.properties_changed(props).await {
                debug!("MPRIS properties_changed failed: {e}");
            }
        }
        self.mpris = Some(server);
    }

    /// Push the player state to the Windows System Media Transport Controls so
    /// media keys and the now-playing panel stay in sync. No-op if SMTC failed
    /// to register.
    #[cfg(target_os = "windows")]
    pub(super) async fn mpris_refresh(&mut self) {
        let state = match self.player_state.lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        if let Some(smtc) = self.smtc.as_mut() {
            smtc.refresh(&state);
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    pub(super) async fn mpris_refresh(&mut self) {}

    /// Report the current track to Deezer's `log.listen` endpoint once we've
    /// played past 30 seconds. Required for the track to appear in the user's
    /// listening history (Favorites > Recently Played).
    pub(super) fn maybe_log_listen(&mut self) {
        const LISTEN_THRESHOLD_SECS: u64 = 30;

        if self.is_offline {
            return;
        }
        let (track, position) = {
            let state = match self.player_state.lock() {
                Ok(s) => s,
                Err(_) => return,
            };
            if state.status != PlaybackStatus::Playing {
                return;
            }
            let Some(track) = state.current_track.clone() else {
                return;
            };
            (track, state.position_secs)
        };

        if position < LISTEN_THRESHOLD_SECS {
            return;
        }
        // User-uploaded tracks (negative SNG_ID) aren't part of Deezer's catalog
        // and can't be logged. Neither are podcast episodes, whose IDs belong to
        // a different namespace than songs.
        if track.is_user_uploaded() || track.direct_stream_url().is_some() {
            return;
        }
        if self.listen_logged_for.as_ref() == Some(&track.track_id) {
            return;
        }
        self.listen_logged_for = Some(track.track_id.clone());

        let client = Arc::clone(&self.client);
        let format = self.config.quality.as_api_format();
        let track_id = track.track_id.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            if let Err(e) = client
                .log_listen(&track_id, format, &track_id, "song_id")
                .await
            {
                debug!(track_id = %track_id, err = %e, "log.listen failed");
            } else {
                debug!(track_id = %track_id, "log.listen sent");
            }
        });
    }
}

/// Resolve a track's CDN URL (token refresh and FALLBACK included) and start
/// streaming it. Returns the stream, the track as served (keeping the identity
/// that was requested) and the quality obtained.
async fn fetch_stream(
    client: Arc<tokio::sync::Mutex<DeezerClient>>,
    cdn_http: deezer_core::CdnClient,
    track: TrackData,
    quality: AudioQuality,
    prebuffer_bytes: usize,
    backoff_max: u64,
    master_key: Option<[u8; 16]>,
    generation: u64,
    not_ready_msg: &'static str,
) -> Result<(StreamReader, TrackData, AudioQuality), String> {
    let start = Instant::now();
    // Lock the client only for the short API calls (token + stream URL),
    // then release it before the potentially long CDN download.
    info!(gen = generation, track_id = %track.track_id, "fetch_task: waiting for client lock");
    // Kept so a FALLBACK substitution below stays invisible to the UI:
    // the played track keeps the id and credits the user picked.
    let requested = track.clone();
    let (track, url, actual_quality) = {
        let lock_wait = Instant::now();
        let client = client.lock().await;
        info!(gen = generation, track_id = %track.track_id, lock_ms = lock_wait.elapsed().as_millis(), "fetch_task: got client lock");

        info!(gen = generation, track_id = %track.track_id, "fetch_task: ensure_track_token");
        let token_start = Instant::now();
        let track = match client.ensure_track_token(&track).await {
            Ok(t) => t,
            Err(e) => {
                warn!(gen = generation, track_id = %track.track_id, err = %e, elapsed_ms = token_start.elapsed().as_millis(), "fetch_task: ensure_track_token FAILED");
                return Err(e.to_string());
            }
        };
        info!(gen = generation, track_id = %track.track_id, elapsed_ms = token_start.elapsed().as_millis(), "fetch_task: ensure_track_token OK");

        info!(gen = generation, track_id = %track.track_id, quality = quality.as_api_format(), "fetch_task: get_stream_url");
        let url_start = Instant::now();
        match client.get_stream_url(&track, quality).await {
            Ok((url, actual_quality)) => {
                info!(gen = generation, track_id = %track.track_id, actual_quality = actual_quality.as_api_format(), elapsed_ms = url_start.elapsed().as_millis(), "fetch_task: get_stream_url OK");
                (track, url, actual_quality)
            }
            Err(first_err) => {
                // Token may be expired — re-fetch track data with a fresh token and retry
                warn!(gen = generation, track_id = %track.track_id, err = %first_err, elapsed_ms = url_start.elapsed().as_millis(), "fetch_task: get_stream_url failed, refreshing token");
                let refresh_start = Instant::now();
                let refreshed = match client.get_track(&track.track_id).await {
                    Ok(t) => t,
                    Err(e) => {
                        warn!(gen = generation, track_id = %track.track_id, err = %e, "fetch_task: token refresh (get_track) FAILED");
                        return Err(e.to_string());
                    }
                };
                info!(gen = generation, track_id = %track.track_id, elapsed_ms = refresh_start.elapsed().as_millis(), "fetch_task: token refreshed, retrying get_stream_url");
                match client.get_stream_url(&refreshed, quality).await {
                    Ok((url, actual_quality)) => {
                        info!(gen = generation, track_id = %track.track_id, actual_quality = actual_quality.as_api_format(), "fetch_task: get_stream_url OK after refresh");
                        (refreshed, url, actual_quality)
                    }
                    Err(_) => {
                        // Try FALLBACK track if available
                        if let Some(ref fb) = refreshed.fallback {
                            info!(gen = generation, track_id = %track.track_id, fallback_id = %fb.track_id, "fetch_task: trying FALLBACK track");
                            match client.get_track(&fb.track_id).await {
                                Ok(fb_track) => {
                                    match client.get_stream_url(&fb_track, quality).await {
                                        Ok((url, actual_quality)) => {
                                            info!(gen = generation, fallback_id = %fb_track.track_id, actual_quality = actual_quality.as_api_format(), "fetch_task: FALLBACK get_stream_url OK");
                                            (fb_track, url, actual_quality)
                                        }
                                        Err(e) => {
                                            warn!(gen = generation, track_id = %track.track_id, fallback_id = %fb_track.track_id, err = %e, "fetch_task: FALLBACK also failed");
                                            return Err(e.to_string());
                                        }
                                    }
                                }
                                Err(e) => {
                                    warn!(gen = generation, fallback_id = %fb.track_id, err = %e, "fetch_task: FALLBACK get_track failed");
                                    return Err(e.to_string());
                                }
                            }
                        } else {
                            warn!(gen = generation, track_id = %track.track_id, "fetch_task: get_stream_url FAILED, no FALLBACK available");
                            return Err(first_err.to_string());
                        }
                    }
                }
            }
        }
        // client lock is dropped here
    };
    info!(gen = generation, track_id = %track.track_id, api_ms = start.elapsed().as_millis(), "fetch_task: client lock released, starting download");

    // Stream + decrypt without holding the client lock: playback starts
    // after a short prebuffer while the rest keeps downloading.
    let dl_start = Instant::now();
    let Some(master_key) = master_key else {
        return Err(not_ready_msg.to_string());
    };
    match deezer_core::player::stream::stream_and_decrypt(
        &url,
        &track.track_id,
        &master_key,
        &cdn_http,
        prebuffer_bytes,
        backoff_max,
    )
    .await
    {
        Ok(reader) => {
            info!(
                gen = generation,
                track_id = %track.track_id,
                prebuffer_ms = dl_start.elapsed().as_millis(),
                total_ms = start.elapsed().as_millis(),
                "fetch_task: stream prebuffered"
            );
            Ok((reader, track.with_identity_of(&requested), actual_quality))
        }
        Err(e) => {
            warn!(
                gen = generation,
                track_id = %track.track_id,
                err = %e,
                dl_ms = dl_start.elapsed().as_millis(),
                total_ms = start.elapsed().as_millis(),
                "fetch_task: stream+decrypt FAILED"
            );
            Err(e.to_string())
        }
    }
}
