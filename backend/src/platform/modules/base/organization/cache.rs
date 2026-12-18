//! 部门全量缓存。
//!
//! 部门树是低频变更的参考数据，而数据权限解析（每个请求的认证上下文）与
//! 「可分配部门」列表都需要完整部门集合。这里把全量部门缓存起来，
//! 数据权限判断直接在缓存上做，避免每次请求都全表扫描 `orgs`。
//!
//! 一致性策略：
//! - 部门增删改后调用 [`invalidate`] 主动失效；
//! - `ORG_CACHE_TTL_SECONDS` 提供 TTL 兜底（0 表示不过期），多实例内存缓存
//!   在 TTL 窗口内可能各自持有旧副本，切换 Redis 后端即可共享同一份缓存。

use super::models::org;
use crate::shared::data_scope::{subtree_ids, OrgNode};
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use sea_orm::EntityTrait;
use std::time::Duration;

/// 全量部门缓存键（实际存储时由缓存服务追加全局前缀）。
pub const ORG_ALL_CACHE_KEY: &str = "orgs:all";

/// 读取全量部门：优先命中缓存，未命中时回源数据库并写回缓存。
pub async fn all_orgs(state: &AppState) -> AppResult<Vec<org::Model>> {
    if let Some(cached) = state
        .cache
        .get_json::<Vec<org::Model>>(ORG_ALL_CACHE_KEY)
        .await
    {
        return Ok(cached);
    }
    let models = org::Entity::find().all(&state.public_db).await?;
    state
        .cache
        .set_json(ORG_ALL_CACHE_KEY, &models, org_cache_ttl(state))
        .await;
    Ok(models)
}

/// 读取部门树节点（数据权限计算用）。
pub async fn org_nodes(state: &AppState) -> AppResult<Vec<OrgNode>> {
    Ok(all_orgs(state)
        .await?
        .into_iter()
        .map(|model| OrgNode {
            id: model.id,
            parent_id: model.parent_id,
        })
        .collect())
}

/// 读取指定部门自身及全部子孙部门（用于「可分配部门」）；root 为空返回空集合。
pub async fn assignable_orgs(state: &AppState, root: Option<i64>) -> AppResult<Vec<org::Model>> {
    let Some(root) = root else {
        return Ok(Vec::new());
    };
    let models = all_orgs(state).await?;
    let nodes = models
        .iter()
        .map(|model| OrgNode {
            id: model.id,
            parent_id: model.parent_id,
        })
        .collect::<Vec<_>>();
    let allowed = subtree_ids(root, &nodes);
    Ok(models
        .into_iter()
        .filter(|model| allowed.contains(&model.id))
        .collect())
}

/// 部门结构变更后失效缓存。
pub async fn invalidate(state: &AppState) {
    state.cache.delete(ORG_ALL_CACHE_KEY).await;
}

/// 部门缓存 TTL；0 表示永不过期，仅依赖写操作失效。
fn org_cache_ttl(state: &AppState) -> Option<Duration> {
    match state.config.cache.org_ttl_seconds {
        0 => None,
        seconds => Some(Duration::from_secs(seconds)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn org_model_survives_cache_json_round_trip() {
        let model = org::Model {
            id: 9_007_199_254_740_993,
            parent_id: Some(2),
            name: "研发部".to_string(),
            code: "rd".to_string(),
            nature: Some("技术".to_string()),
            sort: 3,
            remark: String::new(),
            enabled: true,
            created_at: chrono::NaiveDateTime::default(),
            updated_at: chrono::NaiveDateTime::default(),
        };
        let json = serde_json::to_string(&model).expect("org model serializes");
        let restored: org::Model = serde_json::from_str(&json).expect("org model deserializes");
        assert_eq!(restored.id, model.id);
        assert_eq!(restored.parent_id, model.parent_id);
        assert_eq!(restored.enabled, model.enabled);
    }
}
