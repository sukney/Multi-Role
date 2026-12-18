use crate::platform;
use crate::shared::db::AppState;
use crate::shared::response::not_found_handler;
use axum::routing::get;
use axum::Router;

/// 未注册到 OpenAPI 的写接口描述兜底，确保操作日志不会留下空描述。
///
/// 框架内置了系统管理的基础写接口；新增业务模块时可在这里补一条，
/// 也可以直接在 `#[api_route(summary = "...")]` 上声明。
pub(crate) fn fallback_operation_description(
    method: &str,
    actual_path: &str,
) -> Option<&'static str> {
    let normalized = actual_path
        .strip_prefix("/api")
        .unwrap_or(actual_path)
        .trim_matches('/');
    let mut parts = normalized.split('/').collect::<Vec<_>>();
    if matches!(parts.first().copied(), Some("platform")) {
        parts.remove(0);
    }
    let method = method.to_ascii_uppercase();

    match (method.as_str(), parts.as_slice()) {
        ("POST", ["users"]) => Some("创建用户"),
        ("PUT", ["users", _]) => Some("修改用户"),
        ("DELETE", ["users", _]) => Some("删除用户"),
        ("PUT", ["users", _, "roles"]) => Some("设置用户角色"),
        ("PUT", ["users", _, "password"]) => Some("重置用户密码"),
        ("POST", ["roles"]) => Some("创建角色"),
        ("PUT", ["roles", _]) => Some("修改角色"),
        ("DELETE", ["roles", _]) => Some("删除角色"),
        ("PUT", ["roles", _, "menus"]) => Some("设置角色菜单"),
        ("POST", ["menus"]) => Some("创建菜单"),
        ("PUT", ["menus", _]) => Some("修改菜单"),
        ("DELETE", ["menus", _]) => Some("删除菜单"),
        ("PUT", ["scheduled-tasks", _]) => Some("修改定时任务"),
        _ => None,
    }
}

pub fn api_routes(state: AppState) -> anyhow::Result<Router<AppState>> {
    Ok(Router::new()
        // 平台端：`#[api_route]` 自动注册 + 路由级按钮权限中间件
        .nest(
            "/api/platform",
            crate::shared::permissions::authorized_platform_router(state.clone())
                .map_err(|error| anyhow::anyhow!(error))?,
        )
        .route(
            "/api-docs/platform.json",
            get(platform::routes::openapi_json),
        )
        .route("/swagger-ui", get(platform::routes::swagger_ui_index))
        .route("/api/i18n/config", get(crate::shared::i18n::get_config))
        // 未匹配路由统一返回 404 信封，避免裸空体
        .fallback(not_found_handler))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_routes_have_description_fallbacks() {
        let cases = [
            ("POST", "/api/platform/users", "创建用户"),
            ("PUT", "/api/platform/users/1", "修改用户"),
            ("DELETE", "/api/platform/users/1", "删除用户"),
            ("PUT", "/api/platform/users/1/roles", "设置用户角色"),
            ("PUT", "/api/platform/users/1/password", "重置用户密码"),
            ("POST", "/api/platform/roles", "创建角色"),
            ("PUT", "/api/platform/roles/1", "修改角色"),
            ("DELETE", "/api/platform/roles/1", "删除角色"),
            ("PUT", "/api/platform/roles/1/menus", "设置角色菜单"),
            ("POST", "/api/platform/menus", "创建菜单"),
            ("PUT", "/api/platform/menus/1", "修改菜单"),
            ("DELETE", "/api/platform/menus/1", "删除菜单"),
        ];

        for (method, path, expected) in cases {
            assert_eq!(fallback_operation_description(method, path), Some(expected));
        }
    }
}