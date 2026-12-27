//! 纹理 LRU 缓存：按字节预算淘汰最久未用的纹理（默认 128 MB）。

use std::collections::HashMap;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};

pub const DEFAULT_TEXTURE_BUDGET: usize = 128 * 1024 * 1024;

struct Entry {
    handle: TextureHandle,
    bytes: usize,
    tick: u64,
}

pub struct TextureCache {
    entries: HashMap<String, Entry>,
    budget: usize,
    bytes: usize,
    tick: u64,
    hits: u64,
    misses: u64,
}

impl Default for TextureCache {
    fn default() -> Self {
        Self::new(DEFAULT_TEXTURE_BUDGET)
    }
}

impl TextureCache {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            budget: budget.max(1),
            bytes: 0,
            tick: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub fn budget(&self) -> usize {
        self.budget
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn hits(&self) -> u64 {
        self.hits
    }

    pub fn misses(&self) -> u64 {
        self.misses
    }

    pub fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// 取纹理；命中时刷新 LRU 时间戳。
    pub fn get(&mut self, key: &str) -> Option<&TextureHandle> {
        self.tick += 1;
        let tick = self.tick;
        match self.entries.get_mut(key) {
            Some(entry) => {
                entry.tick = tick;
                self.hits += 1;
                Some(&entry.handle)
            }
            None => {
                self.misses += 1;
                None
            }
        }
    }

    /// 插入纹理（同名覆盖），超出预算时淘汰最久未用的条目。
    pub fn insert(&mut self, ctx: &Context, key: &str, image: ColorImage) -> &TextureHandle {
        let bytes = image.resolution()[0] * image.resolution()[1] * 4;
        if let Some(old) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(old.bytes);
        }
        let handle = ctx.load_texture(format!("xyz-media-{key}"), image, TextureOptions::LINEAR);
        self.tick += 1;
        self.entries.insert(
            key.to_owned(),
            Entry {
                handle,
                bytes,
                tick: self.tick,
            },
        );
        self.bytes += bytes;
        self.evict();
        &self.entries.get(key).expect("just inserted").handle
    }

    /// 命中直接返回；未命中调用 `loader` 解码并插入。
    pub fn get_or_load(
        &mut self,
        ctx: &Context,
        key: &str,
        loader: impl FnOnce() -> Result<ColorImage, String>,
    ) -> Result<&TextureHandle, String> {
        if self.get(key).is_some() {
            return Ok(&self.entries.get(key).expect("just hit").handle);
        }
        let image = loader()?;
        Ok(self.insert(ctx, key, image))
    }

    pub fn remove(&mut self, key: &str) {
        if let Some(old) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(old.bytes);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    fn evict(&mut self) {
        while self.bytes > self.budget && self.entries.len() > 1 {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.tick)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: usize, h: usize) -> ColorImage {
        ColorImage::new([w, h], vec![egui::Color32::WHITE; w * h])
    }

    #[test]
    fn evicts_least_recently_used() {
        let ctx = Context::default();
        let mut cache = TextureCache::new(4 * 4 * 4 * 2);
        cache.insert(&ctx, "a", image(4, 4));
        cache.insert(&ctx, "b", image(4, 4));
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.bytes(), 128);
        assert!(cache.get("a").is_some());
        cache.insert(&ctx, "c", image(4, 4));
        assert_eq!(cache.len(), 2);
        assert!(cache.contains("a"));
        assert!(!cache.contains("b"));
        assert!(cache.contains("c"));
    }

    #[test]
    fn get_or_load_counts_misses_and_hits() {
        let ctx = Context::default();
        let mut cache = TextureCache::default();
        cache
            .get_or_load(&ctx, "x", || Ok(image(2, 2)))
            .expect("load");
        cache
            .get_or_load(&ctx, "x", || Err("should not load".into()))
            .expect("cached");
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);
    }

    #[test]
    fn loader_error_is_propagated() {
        let ctx = Context::default();
        let mut cache = TextureCache::default();
        assert!(cache
            .get_or_load(&ctx, "bad", || Err("boom".into()))
            .is_err());
        assert!(cache.is_empty());
    }
}
