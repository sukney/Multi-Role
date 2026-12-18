//! 路由权限与按钮菜单实时合并生成的只读权限目录。

use crate::platform::modules::base::authorization::models::menu;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::routes::{permission_parts, permission_registrations, RouteAccess, RouteScope};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PermissionRouteView {
    pub method: String,
    pub path: String,
    pub handler: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PermissionMenuBinding {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub name: String,
    #[serde(with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub parent_id: Option<i64>,
    pub parent_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PermissionCatalogItem {
    pub code: String,
    pub scope: String,
    pub resource: String,
    pub action: String,
    /// route：仅路由；frontend：仅前端按钮；both：路由和按钮均已绑定。
    pub source: String,
    pub routes: Vec<PermissionRouteView>,
    pub menu_bindings: Vec<PermissionMenuBinding>,
    /// bound：已绑定按钮；unbound：路由权限尚未绑定按钮。
    pub status: String,
}

#[derive(Debug, Default)]
struct CatalogEntry {
    routes: Vec<PermissionRouteView>,
    menu_bindings: Vec<PermissionMenuBinding>,
}

pub async fn list_permission_catalog(
    db: &DatabaseConnection,
    scope: &str,
) -> AppResult<Vec<PermissionCatalogItem>> {
    if scope != "platform" {
        return Err(AppError::Validation("权限归属只能是 platform".into()));
    }
    let scope_enum = RouteScope::Platform;
    let menus = menu::Entity::find()
        .filter(menu::Column::Scope.eq(scope))
        .all(db)
        .await?;
    let routes = permission_registrations(scope_enum)
        .map(|registration| {
            let RouteAccess::Permission(code) = registration.access else {
                unreachable!("permission_registrations only returns protected routes")
            };
            (
                code.to_string(),
                PermissionRouteView {
                    method: registration.method.as_str().into(),
                    path: registration.path.into(),
                    handler: registration.handler.into(),
                    summary: registration.summary.map(str::to_string),
                },
            )
        })
        .collect();
    Ok(build_permission_catalog(scope, routes, menus))
}

fn build_permission_catalog(
    scope: &str,
    routes: Vec<(String, PermissionRouteView)>,
    menus: Vec<menu::Model>,
) -> Vec<PermissionCatalogItem> {
    let menu_by_id = menus
        .iter()
        .map(|item| (item.id, item))
        .collect::<HashMap<_, _>>();
    let mut entries = BTreeMap::<String, CatalogEntry>::new();
    for (code, route) in routes {
        entries.entry(code).or_default().routes.push(route);
    }
    for menu in menus
        .iter()
        .filter(|item| item.menu_type == "button" && !item.perm_code.trim().is_empty())
    {
        entries
            .entry(menu.perm_code.trim().to_string())
            .or_default()
            .menu_bindings
            .push(PermissionMenuBinding {
                id: menu.id,
                name: menu.name.clone(),
                parent_id: menu.parent_id,
                parent_name: menu
                    .parent_id
                    .and_then(|id| menu_by_id.get(&id))
                    .map(|parent| parent.name.clone()),
            });
    }

    finish_catalog(scope, entries)
}

fn finish_catalog(
    scope: &str,
    entries: BTreeMap<String, CatalogEntry>,
) -> Vec<PermissionCatalogItem> {
    entries
        .into_iter()
        .map(|(code, entry)| {
            let (resource, action) = permission_parts(&code)
                .map(|(resource, action)| (resource.to_string(), action.to_string()))
                .unwrap_or_else(|| (code.clone(), String::new()));
            let source = match (entry.routes.is_empty(), entry.menu_bindings.is_empty()) {
                (false, false) => "both",
                (false, true) => "route",
                (true, false) => "frontend",
                (true, true) => unreachable!("catalog entries always have a source"),
            };
            let status = if entry.menu_bindings.is_empty() {
                "unbound"
            } else {
                "bound"
            };
            PermissionCatalogItem {
                code,
                scope: scope.to_string(),
                resource,
                action,
                source: source.to_string(),
                routes: entry.routes,
                menu_bindings: entry.menu_bindings,
                status: status.to_string(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(id: i64, parent_id: Option<i64>, name: &str, perm_code: &str) -> menu::Model {
        let now = chrono::Utc::now().naive_utc();
        menu::Model {
            id,
            parent_id,
            name: name.into(),
            code: format!("menu-{id}"),
            scope: "platform".into(),
            menu_type: "button".into(),
            perm_code: perm_code.into(),
            path: String::new(),
            icon: String::new(),
            sort: 0,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn merges_route_frontend_and_shared_permissions() {
        let entries = BTreeMap::from([
            (
                "message:send".to_string(),
                CatalogEntry {
                    routes: vec![PermissionRouteView {
                        method: "POST".into(),
                        path: "/platform/messages".into(),
                        handler: "send".into(),
                        summary: Some("发送消息".into()),
                    }],
                    menu_bindings: Vec::new(),
                },
            ),
            (
                "frontend:export".to_string(),
                CatalogEntry {
                    routes: Vec::new(),
                    menu_bindings: vec![PermissionMenuBinding {
                        id: 2,
                        name: "导出".into(),
                        parent_id: Some(1),
                        parent_name: Some("消息".into()),
                    }],
                },
            ),
        ]);
        let catalog = finish_catalog("platform", entries);
        assert_eq!(catalog[0].code, "frontend:export");
        assert_eq!(catalog[0].source, "frontend");
        assert_eq!(catalog[0].status, "bound");
        assert_eq!(catalog[1].source, "route");
        assert_eq!(catalog[1].status, "unbound");
    }

    #[test]
    fn button_bindings_include_parent_names() {
        let parent = menu::Model {
            id: 1,
            menu_type: "menu".into(),
            perm_code: String::new(),
            ..menu(1, None, "消息", "")
        };
        let catalog = build_permission_catalog(
            "platform",
            vec![(
                "message:send".into(),
                PermissionRouteView {
                    method: "POST".into(),
                    path: "/platform/messages".into(),
                    handler: "send".into(),
                    summary: Some("发送消息".into()),
                },
            )],
            vec![
                parent,
                menu(2, Some(1), "发送", "message:send"),
                menu(3, Some(1), "再次发送", "message:send"),
            ],
        );
        assert_eq!(catalog[0].source, "both");
        assert_eq!(catalog[0].status, "bound");
        assert_eq!(catalog[0].menu_bindings.len(), 2);
        assert_eq!(
            catalog[0].menu_bindings[0].parent_name.as_deref(),
            Some("消息")
        );
    }
}
