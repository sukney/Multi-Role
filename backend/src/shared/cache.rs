//! 统一缓存服务：按 `CACHE_BACKEND` 选择进程内存、Redis 或关闭缓存。
//!
//! 三种后端对外暴露同一组异步方法，调用方无需关心实现；缓存未命中或后端不可用时
//! 只返回「未命中」由业务回源数据库，不阻断请求。

use crate::shared::config::{CacheBackend, CacheConfig, RedisConfig};
use redis::aio::ConnectionManager;
use redis::{cmd, Client};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// 内存缓存条目上限，超出时先清理过期项，仍超限则淘汰任意一条。
const MEMORY_MAX_ENTRIES: usize = 10_000;

#[derive(Clone)]
pub struct CacheService {
    backend: BackendKind,
    backend_name: &'static str,
    prefix: String,
    default_ttl: Duration,
    connect_timeout: Duration,
}

#[derive(Clone)]
enum BackendKind {
    /// 进程内内存缓存；键已带前缀。
    Memory(Arc<Mutex<HashMap<String, MemoryEntry>>>),
    /// Redis 共享缓存；`None` 表示连接不可用，读操作按未命中处理。
    Redis(Option<ConnectionManager>),
    /// 关闭缓存。
    Disabled,
}

#[derive(Clone)]
struct MemoryEntry {
    value: String,
    expires_at: Option<Instant>,
}

impl MemoryEntry {
    fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|at| at <= Instant::now())
    }

    /// 与 Redis TTL 语义保持一致：-1 永不过期，-2 已过期。
    fn remaining_seconds(&self) -> i64 {
        match self.expires_at {
            None => -1,
            Some(at) => {
                let now = Instant::now();
                if at <= now {
                    -2
                } else {
                    (at - now).as_secs().max(1) as i64
                }
            }
        }
    }
}

/// 内存缓存锁中毒时继续使用内部数据，避免一次 panic 让缓存永久不可用。
fn lock_memory(
    store: &Arc<Mutex<HashMap<String, MemoryEntry>>>,
) -> MutexGuard<'_, HashMap<String, MemoryEntry>> {
    store.lock().unwrap_or_else(|error| error.into_inner())
}

impl CacheService {
    pub async fn connect(config: &CacheConfig, redis_config: &RedisConfig) -> Self {
        let prefix = normalize_prefix(&config.key_prefix);
        let default_ttl = Duration::from_secs(config.default_ttl_seconds.max(1));
        let connect_timeout = Duration::from_secs(redis_config.connect_timeout_seconds.max(1));
        let backend = match config.backend {
            CacheBackend::Memory => {
                tracing::info!("Cache backend: memory (in-process, single instance)");
                BackendKind::Memory(Arc::new(Mutex::new(HashMap::new())))
            }
            CacheBackend::Redis => {
                tracing::info!("Cache backend: redis");
                BackendKind::Redis(Self::connect_redis(redis_config, connect_timeout).await)
            }
            CacheBackend::Disabled => {
                tracing::info!("Cache backend: disabled (all reads hit the database)");
                BackendKind::Disabled
            }
        };
        Self {
            backend,
            backend_name: config.backend.as_str(),
            prefix,
            default_ttl,
            connect_timeout,
        }
    }

    async fn connect_redis(
        config: &RedisConfig,
        connect_timeout: Duration,
    ) -> Option<ConnectionManager> {
        match Client::open(config.url.as_str()) {
            Ok(client) => {
                match tokio::time::timeout(connect_timeout, ConnectionManager::new(client)).await {
                    Ok(Ok(manager)) => Some(manager),
                    Ok(Err(error)) => {
                        tracing::warn!("Redis connection failed; cache degraded: {error}");
                        None
                    }
                    Err(_) => {
                        tracing::warn!(
                            "Redis connection timed out after {}s; cache degraded",
                            connect_timeout.as_secs()
                        );
                        None
                    }
                }
            }
            Err(error) => {
                tracing::warn!("Invalid Redis URL; cache degraded: {error}");
                None
            }
        }
    }

    pub fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// 当前缓存后端：`memory` / `redis` / `disabled`。
    pub fn backend_name(&self) -> &'static str {
        self.backend_name
    }

    pub fn default_ttl_seconds(&self) -> u64 {
        self.default_ttl.as_secs()
    }

    pub fn is_connected(&self) -> bool {
        match &self.backend {
            BackendKind::Memory(_) => true,
            BackendKind::Redis(manager) => manager.is_some(),
            BackendKind::Disabled => false,
        }
    }

    pub async fn health_check(&self) -> bool {
        match &self.backend {
            BackendKind::Memory(_) => true,
            BackendKind::Disabled => false,
            BackendKind::Redis(manager) => {
                let Some(mut connection) = manager.clone() else {
                    return false;
                };
                tokio::time::timeout(self.connect_timeout, async {
                    let _: String = cmd("PING").query_async(&mut connection).await?;
                    Ok::<_, redis::RedisError>(())
                })
                .await
                .is_ok_and(|result| result.is_ok())
            }
        }
    }

    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let key = self.key(key);
        let raw = match &self.backend {
            BackendKind::Memory(store) => {
                let mut guard = lock_memory(store);
                match guard.get(&key) {
                    Some(entry) if entry.is_expired() => {
                        guard.remove(&key);
                        None
                    }
                    Some(entry) => Some(entry.value.clone()),
                    None => None,
                }
            }
            BackendKind::Disabled => None,
            BackendKind::Redis(manager) => {
                let mut connection = manager.clone()?;
                match cmd("GET")
                    .arg(&key)
                    .query_async::<Option<String>>(&mut connection)
                    .await
                {
                    Ok(value) => value,
                    Err(error) => {
                        tracing::warn!("Redis GET failed for {key}: {error}");
                        return None;
                    }
                }
            }
        }?;
        match serde_json::from_str(&raw) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!("Invalid cached JSON for {key}: {error}");
                None
            }
        }
    }

    pub async fn set_json<T: Serialize>(
        &self,
        key: &str,
        value: &T,
        ttl: Option<Duration>,
    ) -> bool {
        let payload = match serde_json::to_string(value) {
            Ok(payload) => payload,
            Err(error) => {
                tracing::warn!("Cached value is not serializable: {error}");
                return false;
            }
        };
        let key = self.key(key);
        let ttl = ttl.unwrap_or(self.default_ttl);
        match &self.backend {
            BackendKind::Memory(store) => {
                let expires_at = expired_at(ttl);
                let mut guard = lock_memory(store);
                if !guard.contains_key(&key) && guard.len() >= MEMORY_MAX_ENTRIES {
                    guard.retain(|_, entry| !entry.is_expired());
                    if guard.len() >= MEMORY_MAX_ENTRIES {
                        if let Some(evicted) = guard.keys().next().cloned() {
                            guard.remove(&evicted);
                        }
                    }
                }
                guard.insert(
                    key,
                    MemoryEntry {
                        value: payload,
                        expires_at,
                    },
                );
                true
            }
            BackendKind::Disabled => false,
            BackendKind::Redis(manager) => {
                let Some(mut connection) = manager.clone() else {
                    return false;
                };
                let seconds = ttl.as_secs().max(1).min(i64::MAX as u64) as i64;
                match cmd("SET")
                    .arg(&key)
                    .arg(payload)
                    .arg("EX")
                    .arg(seconds)
                    .query_async::<()>(&mut connection)
                    .await
                {
                    Ok(()) => true,
                    Err(error) => {
                        tracing::warn!("Redis SET failed for {key}: {error}");
                        false
                    }
                }
            }
        }
    }

    pub async fn delete(&self, key: &str) -> bool {
        let key = self.key(key);
        match &self.backend {
            BackendKind::Memory(store) => lock_memory(store).remove(&key).is_some(),
            BackendKind::Disabled => false,
            BackendKind::Redis(manager) => {
                let Some(mut connection) = manager.clone() else {
                    return false;
                };
                match cmd("DEL")
                    .arg(&key)
                    .query_async::<i64>(&mut connection)
                    .await
                {
                    Ok(_) => true,
                    Err(error) => {
                        tracing::warn!("Redis DEL failed for {key}: {error}");
                        false
                    }
                }
            }
        }
    }

    pub async fn delete_prefix(&self, prefix: &str) -> usize {
        let pattern = self.key(prefix);
        match &self.backend {
            BackendKind::Memory(store) => {
                let mut guard = lock_memory(store);
                let matched = guard
                    .keys()
                    .filter(|key| key.starts_with(&pattern))
                    .cloned()
                    .collect::<Vec<_>>();
                for key in &matched {
                    guard.remove(key);
                }
                matched.len()
            }
            BackendKind::Disabled => 0,
            BackendKind::Redis(manager) => {
                let Some(mut connection) = manager.clone() else {
                    return 0;
                };
                let pattern = format!("{pattern}*");
                let mut cursor = "0".to_string();
                let mut deleted = 0;
                loop {
                    let (next, keys) = match cmd("SCAN")
                        .arg(&cursor)
                        .arg("MATCH")
                        .arg(&pattern)
                        .arg("COUNT")
                        .arg(100)
                        .query_async::<(String, Vec<String>)>(&mut connection)
                        .await
                    {
                        Ok(result) => result,
                        Err(error) => {
                            tracing::warn!("Redis SCAN failed for {prefix}: {error}");
                            return deleted;
                        }
                    };
                    if !keys.is_empty() {
                        match cmd("DEL")
                            .arg(keys)
                            .query_async::<i64>(&mut connection)
                            .await
                        {
                            Ok(count) => deleted += count as usize,
                            Err(error) => {
                                tracing::warn!("Redis DEL failed for prefix {prefix}: {error}");
                                return deleted;
                            }
                        }
                    }
                    if next == "0" {
                        break;
                    }
                    cursor = next;
                }
                deleted
            }
        }
    }

    pub async fn increment(&self, key: &str) -> Option<i64> {
        let key = self.key(key);
        match &self.backend {
            BackendKind::Memory(store) => {
                let mut guard = lock_memory(store);
                let needs_reset = guard.get(&key).is_none_or(MemoryEntry::is_expired);
                if needs_reset {
                    guard.insert(
                        key,
                        MemoryEntry {
                            value: "1".to_string(),
                            expires_at: None,
                        },
                    );
                    return Some(1);
                }
                let entry = guard.get_mut(&key)?;
                let current = entry.value.trim().parse::<i64>().ok()?;
                let next = current + 1;
                entry.value = next.to_string();
                Some(next)
            }
            BackendKind::Disabled => None,
            BackendKind::Redis(manager) => {
                let mut connection = manager.clone()?;
                match cmd("INCR")
                    .arg(&key)
                    .query_async::<i64>(&mut connection)
                    .await
                {
                    Ok(value) => Some(value),
                    Err(error) => {
                        tracing::warn!("Redis INCR failed for {key}: {error}");
                        None
                    }
                }
            }
        }
    }

    pub async fn ttl(&self, key: &str) -> Option<i64> {
        let key = self.key(key);
        match &self.backend {
            BackendKind::Memory(store) => {
                let mut guard = lock_memory(store);
                match guard.get(&key) {
                    Some(entry) if entry.is_expired() => {
                        guard.remove(&key);
                        Some(-2)
                    }
                    Some(entry) => Some(entry.remaining_seconds()),
                    None => Some(-2),
                }
            }
            BackendKind::Disabled => None,
            BackendKind::Redis(manager) => {
                let mut connection = manager.clone()?;
                match cmd("TTL")
                    .arg(&key)
                    .query_async::<i64>(&mut connection)
                    .await
                {
                    Ok(value) => Some(value),
                    Err(error) => {
                        tracing::warn!("Redis TTL failed for {key}: {error}");
                        None
                    }
                }
            }
        }
    }
}

/// 计算过期时刻；TTL 为 0 视为永不过期（与部门缓存的 0=不过期约定一致）。
fn expired_at(ttl: Duration) -> Option<Instant> {
    if ttl.is_zero() {
        None
    } else {
        Some(Instant::now() + ttl)
    }
}

fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with(':') {
        trimmed.to_string()
    } else {
        format!("{trimmed}:")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cache_config(backend: CacheBackend, prefix: &str) -> CacheConfig {
        CacheConfig {
            backend,
            key_prefix: prefix.to_string(),
            default_ttl_seconds: 30,
            org_ttl_seconds: 60,
        }
    }

    fn redis_config() -> RedisConfig {
        RedisConfig {
            url: std::env::var("TEST_REDIS_URL")
                .unwrap_or_else(|_| "redis://127.0.0.1:6379/0".to_string()),
            connect_timeout_seconds: 1,
        }
    }

    #[tokio::test]
    async fn normalizes_prefix_and_builds_keys() {
        let cache = CacheService::connect(
            &cache_config(CacheBackend::Memory, "axboot"),
            &redis_config(),
        )
        .await;
        assert_eq!(cache.key("dictionary:types"), "axboot:dictionary:types");
        assert_eq!(cache.default_ttl_seconds(), 30);
        assert_eq!(cache.backend_name(), "memory");

        let empty =
            CacheService::connect(&cache_config(CacheBackend::Memory, ""), &redis_config()).await;
        assert_eq!(empty.key("demo"), "demo");
    }

    #[tokio::test]
    async fn memory_backend_supports_get_set_ttl_and_invalidation() {
        let cache =
            CacheService::connect(&cache_config(CacheBackend::Memory, "mem:"), &redis_config())
                .await;
        assert!(cache.is_connected());
        assert!(cache.health_check().await);

        assert!(cache.set_json("a", &json!({"v": 1}), None).await);
        assert_eq!(
            cache.get_json::<serde_json::Value>("a").await,
            Some(json!({"v": 1}))
        );
        assert!(cache.ttl("a").await.is_some_and(|ttl| ttl > 0));
        assert_eq!(cache.get_json::<serde_json::Value>("missing").await, None);
        assert_eq!(cache.ttl("missing").await, Some(-2));

        assert!(cache.set_json("group:1", &json!(1), None).await);
        assert!(cache.set_json("group:2", &json!(2), None).await);
        assert_eq!(cache.delete_prefix("group:").await, 2);
        assert_eq!(cache.get_json::<serde_json::Value>("group:1").await, None);

        assert_eq!(cache.increment("counter").await, Some(1));
        assert_eq!(cache.increment("counter").await, Some(2));
        assert!(cache.delete("counter").await);
        assert!(!cache.delete("counter").await);
    }

    #[tokio::test]
    async fn disabled_backend_degrades_without_errors() {
        let cache = CacheService::connect(
            &cache_config(CacheBackend::Disabled, "test:"),
            &redis_config(),
        )
        .await;
        assert!(!cache.is_connected());
        assert!(!cache.health_check().await);
        assert_eq!(cache.get_json::<serde_json::Value>("missing").await, None);
        assert!(!cache.set_json("key", &json!({"ok": true}), None).await);
        assert!(!cache.delete("key").await);
        assert_eq!(cache.delete_prefix("namespace:").await, 0);
        assert_eq!(cache.increment("counter").await, None);
        assert_eq!(cache.ttl("key").await, None);
    }

    #[tokio::test]
    async fn redis_round_trip_when_test_url_is_configured() {
        let Ok(url) = std::env::var("TEST_REDIS_URL") else {
            return;
        };
        let prefix = format!("axboot_test_{}:", uuid::Uuid::new_v4().simple());
        let mut redis = redis_config();
        redis.url = url;
        let cache =
            CacheService::connect(&cache_config(CacheBackend::Redis, &prefix), &redis).await;
        assert!(cache.health_check().await);

        assert!(
            cache
                .set_json(
                    "value",
                    &json!({"name": "redis"}),
                    Some(Duration::from_secs(30))
                )
                .await
        );
        assert_eq!(
            cache.get_json::<serde_json::Value>("value").await,
            Some(json!({"name": "redis"}))
        );
        assert!(cache.ttl("value").await.is_some_and(|ttl| ttl > 0));
        assert_eq!(cache.increment("counter").await, Some(1));
        assert_eq!(cache.increment("counter").await, Some(2));
        assert!(cache.delete("value").await);
        assert_eq!(cache.get_json::<serde_json::Value>("value").await, None);
        assert!(cache.delete_prefix("").await > 0);
    }
}
