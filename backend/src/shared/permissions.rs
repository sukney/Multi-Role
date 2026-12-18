//! 平台路由级按钮权限中间件。

use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppError;
use crate::shared::routes::{route_access, RouteAccess, RouteMethod, RouteScope};
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::Response;
use axum::Router;

fn axum_method(method: &axum::http::Method) -> Option<RouteMethod> {
    match *method {
        axum::http::Method::GET => Some(RouteMethod::Get),
        axum::http::Method::POST => Some(RouteMethod::Post),
        axum::http::Method::PUT => Some(RouteMethod::Put),
        axum::http::Method::DELETE => Some(RouteMethod::Delete),
        axum::http::Method::PATCH => Some(RouteMethod::Patch),
        axum::http::Method::HEAD => Some(RouteMethod::Head),
        axum::http::Method::OPTIONS => Some(RouteMethod::Options),
        _ => None,
    }
}

fn matched_api_path(matched: &str) -> String {
    if matched.starts_with("/api/") {
        matched.to_string()
    } else {
        format!("/api/platform{matched}")
    }
}

/// 在已匹配路径的 Router 上安装鉴权；未匹配的 fallback 仍交给后续 404 处理。
pub fn authorized_platform_router(state: AppState) -> Result<Router<AppState>, String> {
    let router = super::routes::router_for_scope(RouteScope::Platform)?;
    Ok(router.layer(from_fn_with_state(state, authorize_platform)))
}

async fn authorize_platform(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let (mut parts, body) = request.into_parts();
    let Some(matched) = parts.extensions.get::<MatchedPath>() else {
        return Ok(next.run(Request::from_parts(parts, body)).await);
    };
    let path = matched_api_path(matched.as_str());
    let Some(method) = axum_method(&parts.method) else {
        return Err(AppError::Forbidden("无权访问该资源".into()));
    };
    // 已匹配但查不到声明时默认拒绝，避免新增路由漏配权限后放行。
    let Some(access) = route_access(RouteScope::Platform, &path, method) else {
        return Err(AppError::Forbidden("路由未声明访问级别".into()));
    };
    if access == RouteAccess::Public {
        return Ok(next.run(Request::from_parts(parts, body)).await);
    }

    let context = PlatformRequestContext::load(&mut parts, &state).await?;
    if let RouteAccess::Permission(permission) = access {
        if !context.has_permission(permission) {
            return Err(AppError::Forbidden(format!("缺少权限: {permission}")));
        }
    }
    Ok(next.run(Request::from_parts(parts, body)).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::routing::get;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn platform_router(state: AppState) -> Router {
        Router::new()
            .route("/api/platform/users/{id}", get(|| async { StatusCode::OK }))
            .layer(from_fn_with_state(state.clone(), authorize_platform))
            .with_state(state)
    }

    #[tokio::test]
    async fn platform_permission_enforces_dynamic_template_and_super_admin_bypass() {
        let app = platform_router(AppState::for_tests().await);
        for (permission, role, expected) in [
            ("user:read", "admin", StatusCode::OK),
            ("user:read:extra", "admin", StatusCode::FORBIDDEN),
            ("", "super_admin", StatusCode::OK),
        ] {
            let mut request = Request::builder()
                .uri("/api/platform/users/42")
                .body(axum::body::Body::empty())
                .unwrap();
            request
                .extensions_mut()
                .insert(Arc::new(crate::platform::context::test_context(
                    permission, role,
                )));
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(
                response.status(),
                expected,
                "role: {role}, permission: {permission}"
            );
        }
    }

    #[tokio::test]
    async fn request_context_is_reused_by_repeated_loads() {
        let state = AppState::for_tests().await;
        let platform = Arc::new(crate::platform::context::test_context("user:read", "admin"));
        let (mut parts, _) = Request::builder()
            .uri("/api/platform/users")
            .body(axum::body::Body::empty())
            .unwrap()
            .into_parts();
        parts.extensions.insert(platform.clone());
        let first = PlatformRequestContext::load(&mut parts, &state)
            .await
            .unwrap();
        let second = PlatformRequestContext::load(&mut parts, &state)
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn matched_path_is_normalized_for_nested_and_direct_routers() {
        assert_eq!(
            matched_api_path("/api/platform/users/{id}"),
            "/api/platform/users/{id}"
        );
        assert_eq!(matched_api_path("/users/{id}"), "/api/platform/users/{id}");
    }

    #[test]
    fn permission_lookup_is_exact_and_scope_isolated() {
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/users/{id}",
                RouteMethod::Get
            ),
            Some(RouteAccess::Permission("user:read"))
        );
        assert_eq!(
            route_access(
                RouteScope::Platform,
                "/api/platform/users/42",
                RouteMethod::Get
            ),
            None
        );
    }
}
