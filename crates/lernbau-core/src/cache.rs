use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};

use crate::llm::{CompletionRequest, LlmClient};

#[derive(Clone, Debug)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_for(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    pub fn get(&self, key: &str) -> Option<String> {
        fs::read_to_string(self.path_for(key)).ok()
    }

    pub fn put(&self, key: &str, raw: &str) -> Result<()> {
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("Cache-Ordner {} nicht anlegbar", self.dir.display()))?;
        fs::write(self.path_for(key), raw)
            .with_context(|| format!("Cache-Datei für {key} nicht schreibbar"))
    }
}

pub struct CachingClient<'a> {
    inner: &'a dyn LlmClient,
    cache: &'a Cache,
    namespace: String,
    enabled: bool,
    hits: AtomicUsize,
}

impl<'a> CachingClient<'a> {
    pub fn new(inner: &'a dyn LlmClient, cache: &'a Cache, namespace: &str, enabled: bool) -> Self {
        Self {
            inner,
            cache,
            namespace: namespace.to_string(),
            enabled,
            hits: AtomicUsize::new(0),
        }
    }

    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl LlmClient for CachingClient<'_> {
    fn complete(&self, request: &CompletionRequest) -> anyhow::Result<String> {
        if !self.enabled {
            return self.inner.complete(request);
        }
        let key = request.cache_key(&self.namespace);
        if let Some(raw) = self.cache.get(&key) {
            self.hits.fetch_add(1, Ordering::SeqCst);
            return Ok(raw);
        }
        let raw = self.inner.complete(request)?;
        let _ = self.cache.put(&key, &raw);
        Ok(raw)
    }
}
