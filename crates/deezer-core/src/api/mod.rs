pub mod auth;
pub mod cache;
pub mod gateway;
pub mod lyrics;
pub mod media;
pub mod models;

use std::sync::{Arc, Mutex};

use reqwest::cookie::Jar;
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::api::auth::Session;
use crate::api::models::DeezerError;
use crate::config::Config;
use cache::ResponseCache;

pub struct DeezerClient {
    pub(crate) http: Client,
    pub(crate) cookie_jar: Arc<Jar>,
    pub(crate) session: Option<Session>,
    /// Cached JWT for pipe.deezer.com GraphQL API. Lazily fetched.
    pub(crate) jwt_cache: Mutex<Option<String>>,
    /// LRU cache of API responses (memory + disk), TTL from config.
    cache: Mutex<ResponseCache>,
}

impl DeezerClient {
    pub fn new() -> Result<Self, DeezerError> {
        let cookie_jar = Arc::new(Jar::default());

        let http = Client::builder()
            .cookie_provider(Arc::clone(&cookie_jar))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(30))
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let ttl_secs = Config::load().cache_ttl_secs;
        Ok(Self {
            http,
            cookie_jar,
            session: None,
            jwt_cache: Mutex::new(None),
            cache: Mutex::new(ResponseCache::load(ttl_secs)),
        })
    }

    /// Return a cached API response for `key`, if present and not expired.
    pub(crate) fn cache_get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.cache.lock().ok()?.get(key)
    }

    /// Store an API response under `key` (memory + disk).
    pub(crate) fn cache_put<T: Serialize>(&self, key: &str, value: &T) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.put(key, value);
        }
    }

    /// Drop every cached API response (memory and disk), forcing the next
    /// access to hit the API again.
    pub fn invalidate_cache(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.invalidate();
        }
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn is_authenticated(&self) -> bool {
        self.session.is_some()
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }
}
