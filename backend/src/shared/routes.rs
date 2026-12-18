//! 由 `#[api_route]` 自动收集的 HTTP 路由注册表。

use crate::shared::db::AppState;
use axum::handler::Handler;
use axum::routing::{delete, get, head, options, patch, post, put, MethodRouter};
use axum::Router;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RouteScope {
    Platform,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[allow(dead_code)] // 供 api_route 按需构造；当前业务仅使用其中部分方法。
pub enum RouteMethod {
    Get,
    Post,
    Put,
    Delete,
    Patch,
    Head,
    Options,
}

impl RouteMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RouteAccess {
    Public,
    Authenticated,
    Permission(&'static str),
}

impl RouteAccess {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Authenticated => "authenticated",
            Self::Permission(_) => "permission",
        }
    }
}

pub type RouteMap = BTreeMap<String, MethodRouter<AppState>>;
pub(crate) type RouteDocumentInstaller =
    fn(&mut utoipa::openapi::Paths, &mut utoipa::openapi::Components);

pub struct RouteRegistration {
    pub scope: RouteScope,
    pub path: &'static str,
    pub method: RouteMethod,
    pub handler: &'static str,
    pub required_permission: Option<&'static str>,
    pub access: RouteAccess,
    pub summary: Option<&'static str>,
    pub skip_operation_log: bool,
    pub(crate) install: fn(&mut RouteMap),
    pub(crate) document: RouteDocumentInstaller,
}

type RouteAccessIndex = BTreeMap<(RouteScope, String, RouteMethod), RouteAccess>;

fn route_access_index() -> &'static RouteAccessIndex {
    static INDEX: OnceLock<RouteAccessIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        inventory::iter::<RouteRegistration>()
            .map(|registration| {
                (
                    (
                        registration.scope,
                        format!("/api{}", registration.path),
                        registration.method,
                    ),
                    registration.access,
                )
            })
            .collect()
    })
}

/// 按 Axum 匹配到的路由模板查询访问级别；HEAD 复用 GET 路由声明。
pub fn route_access(
    scope: RouteScope,
    matched_path: &str,
    method: RouteMethod,
) -> Option<RouteAccess> {
    let index = route_access_index();
    index
        .get(&(scope, matched_path.to_string(), method))
        .copied()
        .or_else(|| {
            (method == RouteMethod::Head)
                .then(|| index.get(&(scope, matched_path.to_string(), RouteMethod::Get)))
                .flatten()
                .copied()
        })
}

/// 查询实际请求是否命中标注了 `#[skip_operation_log]` 的路由。
///
/// 全局日志中间件位于路由匹配之前，因此不能依赖 `MatchedPath`，
/// 这里按注册表匹配路径模板，并在进程内缓存需要排除的路由。
pub fn skips_operation_log(scope: RouteScope, actual_path: &str, method: &str) -> bool {
    static SKIP_ROUTES: OnceLock<Vec<&'static RouteRegistration>> = OnceLock::new();
    SKIP_ROUTES
        .get_or_init(|| {
            inventory::iter::<RouteRegistration>()
                .filter(|registration| registration.skip_operation_log)
                .collect()
        })
        .iter()
        .any(|registration| {
            registration.scope == scope
                && registration.method.as_str().eq_ignore_ascii_case(method)
                && route_template_matches(registration.path, actual_path)
        })
}

fn route_template_matches(template: &str, actual: &str) -> bool {
    let template = template.strip_prefix("/api").unwrap_or(template);
    let actual = actual.strip_prefix("/api").unwrap_or(actual);
    let mut template_segments = template.trim_matches('/').split('/');
    let mut actual_segments = actual.trim_matches('/').split('/');

    loop {
        match (template_segments.next(), actual_segments.next()) {
            (None, None) => return true,
            (Some(template), Some(actual))
                if (template.starts_with('{') && template.ends_with('}')) || template == actual => {
            }
            _ => return false,
        }
    }
}

/// 返回指定 scope 已声明权限码的路由，供权限目录与 OpenAPI 元数据共用。
pub fn permission_registrations(
    scope: RouteScope,
) -> impl Iterator<Item = &'static RouteRegistration> {
    inventory::iter::<RouteRegistration>().filter(move |registration| {
        registration.scope == scope && matches!(registration.access, RouteAccess::Permission(_))
    })
}

/// 菜单保存与路由宏共用同一权限码约束。
pub fn validate_permission_code(code: &str) -> Result<(), String> {
    if permission_parts(code).is_some() {
        Ok(())
    } else {
        Err("权限码格式必须为 <资源>:<动作>，使用小写字母、数字、下划线，最大长度 100".into())
    }
}

pub fn permission_parts(code: &str) -> Option<(&str, &str)> {
    let (resource, action) = code.split_once(':')?;
    let valid = code.len() <= 100
        && !resource.is_empty()
        && !action.is_empty()
        && !action.contains(':')
        && [resource, action].iter().all(|part| {
            part.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        });
    valid.then_some((resource, action))
}

inventory::collect!(RouteRegistration);

pub fn install_route<H, T>(
    routes: &mut RouteMap,
    path: &'static str,
    method: RouteMethod,
    handler: H,
) where
    H: Handler<T, AppState> + Clone + Send + Sync + 'static,
    T: 'static,
{
    let Some(relative_path) = scoped_path(path) else {
        panic!("api_route 路径必须以 /platform/ 开头：{path}");
    };
    let method_router = match method {
        RouteMethod::Get => get(handler),
        RouteMethod::Post => post(handler),
        RouteMethod::Put => put(handler),
        RouteMethod::Delete => delete(handler),
        RouteMethod::Patch => patch(handler),
        RouteMethod::Head => head(handler),
        RouteMethod::Options => options(handler),
    };
    let entry = routes.entry(relative_path.to_string()).or_default();
    let combined = std::mem::take(entry).merge(method_router);
    *entry = combined;
}

pub fn validate_routes() -> Result<(), String> {
    validate_registrations(inventory::iter::<RouteRegistration>())
}

pub fn router_for_scope(scope: RouteScope) -> Result<Router<AppState>, String> {
    validate_routes()?;
    let mut routes = RouteMap::new();
    for registration in inventory::iter::<RouteRegistration>() {
        if registration.scope == scope {
            (registration.install)(&mut routes);
        }
    }

    let mut router = Router::new();
    for (path, method_router) in routes {
        router = router.route(&path, method_router);
    }
    Ok(router)
}

fn scoped_path(path: &str) -> Option<&str> {
    path.strip_prefix("/platform")
}

fn validate_registrations<'a>(
    registrations: impl IntoIterator<Item = &'a RouteRegistration>,
) -> Result<(), String> {
    let mut registrations = registrations.into_iter().collect::<Vec<_>>();
    registrations.sort_by_key(|registration| {
        (
            registration.scope,
            registration.path,
            registration.method,
            registration.handler,
        )
    });

    let mut errors = Vec::new();
    let mut exact = BTreeMap::new();
    let mut shapes = BTreeMap::new();
    for registration in registrations {
        let expected_prefix = "/platform/";
        if !registration.path.starts_with(expected_prefix) {
            errors.push(format!(
                "路由 {} 的路径与注册 scope 不一致：{} 必须以 {expected_prefix} 开头",
                registration.handler, registration.path
            ));
            continue;
        }
        let relative_path =
            scoped_path(registration.path).expect("scope prefix was validated above");
        let normalized = match normalize_template(relative_path) {
            Ok(normalized) => normalized,
            Err(error) => {
                errors.push(format!("路由 {} 的路径无效：{error}", registration.handler));
                continue;
            }
        };

        match registration.access {
            RouteAccess::Permission(permission) => {
                if registration.required_permission != Some(permission) {
                    errors.push(format!(
                        "路由 {} 的 permission 元数据不一致：{} {:?}",
                        registration.handler, registration.path, registration.required_permission
                    ));
                }
                if let Err(error) = validate_permission_code(permission) {
                    errors.push(format!(
                        "路由 {} 的权限码无效：{error}",
                        registration.handler
                    ));
                }
            }
            RouteAccess::Public | RouteAccess::Authenticated
                if registration.required_permission.is_some() =>
            {
                errors.push(format!(
                    "路由 {} 的 access 与 permission 元数据冲突",
                    registration.handler
                ));
            }
            _ => {}
        }

        let key = (registration.scope, relative_path, registration.method);
        if let Some(previous) = exact.insert(key, registration.handler) {
            errors.push(format!(
                "重复路由 {} {}（{} 与 {}）",
                registration.method.as_str(),
                registration.path,
                previous,
                registration.handler
            ));
        }

        let shape_key = (registration.scope, normalized);
        if let Some((previous_path, _)) = shapes.get(&shape_key) {
            if previous_path != &relative_path {
                errors.push(format!(
                    "路由路径冲突：{} 与 {} 的结构相同，Axum 无法区分不同的参数名",
                    registration.path, previous_path
                ));
            }
        } else {
            shapes.insert(shape_key, (relative_path, registration.method));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        errors.sort();
        errors.dedup();
        Err(format!(
            "检测到 {} 个路由注册错误：\n- {}",
            errors.len(),
            errors.join("\n- ")
        ))
    }
}

fn normalize_template(path: &str) -> Result<String, String> {
    if !path.starts_with('/') || path.ends_with('/') {
        return Err("必须以 / 开头且不能以 / 结尾".to_string());
    }

    let mut normalized = String::new();
    for segment in path.split('/').skip(1) {
        if segment.is_empty() {
            return Err("不能包含空路径段".to_string());
        }
        if segment.starts_with('{') && segment.ends_with('}') {
            let name = &segment[1..segment.len() - 1];
            if name.is_empty() || name.contains(['{', '}', '*']) {
                return Err(format!("路径参数无效：{segment}"));
            }
            normalized.push_str("/{}");
        } else if segment.contains(['{', '}', '*']) {
            return Err(format!("路径段无效：{segment}"));
        } else {
            normalized.push('/');
            normalized.push_str(segment);
        }
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(
        scope: RouteScope,
        path: &'static str,
        method: RouteMethod,
        handler: &'static str,
    ) -> RouteRegistration {
        RouteRegistration {
            scope,
            path,
            method,
            handler,
            required_permission: Some("user:read"),
            access: RouteAccess::Permission("user:read"),
            summary: None,
            skip_operation_log: false,
            install: |_| {},
            document: |_, _| {},
        }
    }

    #[test]
    fn allows_same_path_with_different_methods() {
        let routes = [
            registration(
                RouteScope::Platform,
                "/platform/users",
                RouteMethod::Get,
                "list",
            ),
            registration(
                RouteScope::Platform,
                "/platform/users",
                RouteMethod::Post,
                "create",
            ),
        ];

        assert!(validate_registrations(&routes).is_ok());
    }

    #[test]
    fn rejects_duplicate_method_and_path() {
        let routes = [
            registration(
                RouteScope::Platform,
                "/platform/users",
                RouteMethod::Get,
                "list",
            ),
            registration(
                RouteScope::Platform,
                "/platform/users",
                RouteMethod::Get,
                "list_copy",
            ),
        ];

        let error = validate_registrations(&routes).unwrap_err();
        assert!(error.contains("重复路由 GET /platform/users"), "{error}");
        assert!(error.contains("list"), "{error}");
        assert!(error.contains("list_copy"), "{error}");
    }

    #[test]
    fn rejects_templates_with_different_parameter_names() {
        let routes = [
            registration(
                RouteScope::Platform,
                "/platform/users/{id}",
                RouteMethod::Get,
                "get",
            ),
            registration(
                RouteScope::Platform,
                "/platform/users/{user_id}",
                RouteMethod::Put,
                "update",
            ),
        ];

        let error = validate_registrations(&routes).unwrap_err();
        assert!(error.contains("路由路径冲突"), "{error}");
    }

    #[test]
    fn rejects_invalid_paths_and_reports_all_errors() {
        let routes = [
            registration(
                RouteScope::Platform,
                "/platform/users",
                RouteMethod::Get,
                "list",
            ),
            registration(
                RouteScope::Platform,
                "/platform/users/",
                RouteMethod::Get,
                "trailing",
            ),
            registration(
                RouteScope::Platform,
                "/other/users",
                RouteMethod::Get,
                "scope",
            ),
        ];

        let error = validate_registrations(&routes).unwrap_err();
        assert!(error.contains("2 个路由注册错误"), "{error}");
        assert!(error.contains("不能以 / 结尾"), "{error}");
        assert!(error.contains("路径与注册 scope 不一致"), "{error}");
    }

    #[test]
    fn registered_application_routes_are_valid() {
        let routes = inventory::iter::<RouteRegistration>().collect::<Vec<_>>();
        assert!(!routes.is_empty());
        assert!(validate_registrations(routes).is_ok());
    }

    #[test]
    fn platform_router_can_be_built() {
        assert!(router_for_scope(RouteScope::Platform).is_ok());
    }

    #[test]
    fn parameter_names_do_not_affect_normalized_shape() {
        assert_eq!(
            normalize_template("/users/{id}/roles").unwrap(),
            "/users/{}/roles"
        );
        assert_eq!(
            normalize_template("/users/{id}/roles").unwrap(),
            normalize_template("/users/{user_id}/roles").unwrap()
        );
    }

    #[test]
    fn validates_parameters_without_allowing_wildcards() {
        assert!(normalize_template("/files/{*path}").is_err());
        assert!(normalize_template("/files/prefix-{id}").is_err());
    }

    #[test]
    fn permission_codes_are_strict_and_shared_with_menu_validation() {
        for code in ["user:read", "menu:manage", "message2:send_all"] {
            assert!(validate_permission_code(code).is_ok());
            assert!(permission_parts(code).is_some());
        }
        for code in [
            "",
            "user",
            "User:read",
            "user:*",
            "user:read:extra",
            " user:read",
        ] {
            assert!(validate_permission_code(code).is_err(), "不应接受 {code:?}");
            assert!(permission_parts(code).is_none());
        }
        let too_long = format!("{}:read", "a".repeat(96));
        assert!(validate_permission_code(&too_long).is_err());
    }

    #[test]
    fn route_access_uses_templates_and_head_falls_back_to_get() {
        let expected = RouteAccess::Permission("user:read");
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/users/{id}",
                RouteMethod::Get
            ),
            Some(expected)
        );
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/users/{id}",
                RouteMethod::Head
            ),
            Some(expected)
        );
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/unknown/{id}",
                RouteMethod::Get
            ),
            None
        );
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/users/123",
                RouteMethod::Get
            ),
            None
        );
    }

    #[test]
    fn operation_log_skip_matches_method_and_parameterized_path() {
        assert!(route_template_matches(
            "/platform/users/{id}",
            "/api/platform/users/123"
        ));
        assert!(!route_template_matches(
            "/platform/users/{id}",
            "/api/platform/roles/123"
        ));
        assert!(!route_template_matches(
            "/platform/users/{id}",
            "/api/platform/users/123/roles"
        ));
    }

    #[test]
    fn operation_log_skip_defaults_to_false_without_marked_routes() {
        assert!(!skips_operation_log(
            RouteScope::Platform,
            "/api/platform/users",
            "POST"
        ));
        assert!(!skips_operation_log(
            RouteScope::Platform,
            "/api/platform/users/123",
            "GET"
        ));
    }

    #[test]
    fn scoped_path_removes_only_the_platform_prefix() {
        assert_eq!(scoped_path("/platform/users"), Some("/users"));
        assert_eq!(scoped_path("/platform"), Some(""));
        assert_eq!(scoped_path("/api/platform/users"), None);
        assert_eq!(scoped_path("/other/users"), None);
    }
}
