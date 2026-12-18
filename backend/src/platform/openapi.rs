//! 平台 OpenAPI 文档与审计接口描述提取。

use std::sync::OnceLock;

use utoipa::openapi::{Info, OpenApi};

use crate::shared::openapi::build_scoped_openapi;
use crate::shared::routes::RouteScope;

pub(crate) fn platform_openapi() -> &'static OpenApi {
    static DOCUMENT: OnceLock<OpenApi> = OnceLock::new();
    DOCUMENT.get_or_init(|| {
        std::thread::Builder::new()
            .name("platform-openapi".to_string())
            .stack_size(8 * 1024 * 1024)
            .spawn(build_platform_openapi)
            .expect("failed to start OpenAPI builder thread")
            .join()
            .expect("OpenAPI builder thread panicked")
    })
}

fn build_platform_openapi() -> OpenApi {
    let mut info = Info::new("Platform API", env!("CARGO_PKG_VERSION"));
    info.description = Some(
        "平台管理接口（需要 JWT token 认证）。统一响应信封：所有接口返回 {code,msg,data}；成功 code=0、msg=\"ok\"、data 为下方各接口描述的负载内容；错误 code 与 HTTP 状态一致（如 400/401/403/404/423/500）、msg 为中文提示、data 为 null。"
            .to_string(),
    );
    build_scoped_openapi(RouteScope::Platform, info)
}

/// 从 utoipa 注解中按方法和实际路径提取接口说明。
pub(crate) fn operation_description(method: &str, actual_path: &str) -> String {
    let openapi = platform_openapi();
    let normalized = actual_path.strip_prefix("/api").unwrap_or(actual_path);
    let target_method = method.to_ascii_lowercase();
    let description = openapi
        .paths
        .paths
        .iter()
        .find_map(|(template, item)| {
            if !path_template_matches(template, normalized) {
                return None;
            }
            let operation = match target_method.as_str() {
                "get" => item.get.as_ref(),
                "post" => item.post.as_ref(),
                "put" => item.put.as_ref(),
                "delete" => item.delete.as_ref(),
                "patch" => item.patch.as_ref(),
                _ => None,
            }?;
            operation
                .summary
                .clone()
                .or_else(|| operation.description.clone())
        })
        .unwrap_or_default();
    if !description.is_empty() {
        return description;
    }
    crate::routes::fallback_operation_description(method, actual_path)
        .unwrap_or_default()
        .to_string()
}

fn path_template_matches(template: &str, actual: &str) -> bool {
    let template_segments: Vec<_> = template.trim_matches('/').split('/').collect();
    let actual_segments: Vec<_> = actual.trim_matches('/').split('/').collect();
    template_segments.len() == actual_segments.len()
        && template_segments
            .iter()
            .zip(actual_segments)
            .all(|(a, b)| (a.starts_with('{') && a.ends_with('}')) || *a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn openapi_document() -> &'static serde_json::Value {
        static DOCUMENT: OnceLock<serde_json::Value> = OnceLock::new();
        DOCUMENT.get_or_init(|| {
            std::thread::Builder::new()
                .name("platform-openapi-test".to_string())
                .stack_size(8 * 1024 * 1024)
                .spawn(|| serde_json::to_value(platform_openapi()).unwrap())
                .expect("failed to start OpenAPI test thread")
                .join()
                .expect("OpenAPI test thread panicked")
        })
    }

    #[test]
    fn openapi_uses_api_server_prefix() {
        let document = openapi_document();
        assert_eq!(document["servers"][0]["url"], "/api");
    }

    #[test]
    fn login_request_marks_account_and_password_required() {
        let document = openapi_document();
        let required = document["components"]["schemas"]["LoginRequest"]["required"]
            .as_array()
            .expect("LoginRequest 缺少 required 定义");
        for field in ["account", "password"] {
            assert!(
                required.iter().any(|value| value == field),
                "LoginRequest 应将 {field} 标记为必填"
            );
        }
    }

    #[test]
    fn openapi_describes_id_fields_as_strings() {
        let document = openapi_document();
        let schemas = &document["components"]["schemas"];
        for name in ["TaskResponse", "LogResponse"] {
            assert_eq!(schemas[name]["properties"]["id"]["type"], "string");
        }
    }

    #[test]
    fn paged_routes_document_all_query_parameters() {
        let document = openapi_document();
        let expected = [
            "page",
            "pageSize",
            "sortBy",
            "sortOrder",
            "filters",
            "keyword",
        ];
        for path in [
            "/platform/users",
            "/platform/roles",
            "/platform/scheduled-tasks",
            "/platform/scheduled-tasks/{id}/logs",
            "/platform/logs/login",
            "/platform/logs/operation",
            "/platform/logs/error",
        ] {
            let parameters = document["paths"][path]["get"]["parameters"]
                .as_array()
                .unwrap_or_else(|| panic!("{path} 缺少查询参数"));
            for name in expected {
                let parameter = parameters
                    .iter()
                    .find(|parameter| parameter["in"] == "query" && parameter["name"] == name)
                    .unwrap_or_else(|| panic!("{path} 缺少查询参数 {name}"));
                assert_eq!(parameter["required"], false, "{path} 的 {name} 应可省略");
                assert!(
                    parameter["description"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty()),
                    "{path} 的 {name} 缺少说明"
                );
            }
        }
    }

    #[test]
    fn full_list_routes_document_only_supported_query_parameters() {
        let document = openapi_document();
        let expected = ["sortBy", "sortOrder", "filters", "keyword"];
        for path in ["/platform/orgs", "/platform/menus"] {
            let parameters = document["paths"][path]["get"]["parameters"]
                .as_array()
                .unwrap_or_else(|| panic!("{path} 缺少查询参数"));
            for name in expected {
                assert!(parameters
                    .iter()
                    .any(|parameter| { parameter["in"] == "query" && parameter["name"] == name }));
            }
            for name in ["page", "pageSize"] {
                assert!(parameters.iter().all(|parameter| parameter["name"] != name));
            }
        }
    }

    #[test]
    fn request_and_query_constraints_are_documented() {
        let document = openapi_document();
        let menu = &document["components"]["schemas"]["MenuRequest"]["properties"];
        for (field, max_length) in [
            ("name", 100),
            ("code", 100),
            ("scope", 20),
            ("path", 200),
            ("icon", 100),
            ("menu_type", 20),
            ("perm_code", 100),
        ] {
            assert_eq!(
                menu[field]["maxLength"], max_length,
                "MenuRequest.{field} 缺少最大长度约束"
            );
        }

        let parameters = document["paths"]["/platform/users"]["get"]["parameters"]
            .as_array()
            .expect("用户列表缺少查询参数");
        for (name, max_length) in [
            ("sortBy", 100),
            ("sortOrder", 4),
            ("filters", 65536),
            ("keyword", 200),
        ] {
            let parameter = parameters
                .iter()
                .find(|parameter| parameter["in"] == "query" && parameter["name"] == name)
                .unwrap_or_else(|| panic!("缺少查询参数 {name}"));
            assert_eq!(parameter["schema"]["maxLength"], max_length);
        }
    }

    #[test]
    fn model_properties_have_business_descriptions() {
        let document = openapi_document();
        let schemas = &document["components"]["schemas"];
        for (model, property) in [
            ("PageQuery", "page"),
            ("PageQuery", "filters"),
            ("SettingView", "effective_config"),
            ("DictionaryTypeView", "code"),
            ("SaveSettingRequest", "config"),
        ] {
            let description = schemas[model]["properties"][property]["description"]
                .as_str()
                .unwrap_or_else(|| panic!("{model}.{property} 缺少字段说明"));
            assert!(!description.trim().is_empty());
        }
        assert_eq!(
            schemas["SaveSettingRequest"]["required"],
            serde_json::json!(["config"])
        );
        assert!(schemas["SaveSettingRequest"]["properties"]
            .get("category")
            .is_none());
    }

    #[test]
    fn operation_descriptions_cover_delete_and_unregistered_write_routes() {
        assert_eq!(
            operation_description("DELETE", "/api/platform/users/123"),
            "删除平台用户"
        );
        assert_eq!(
            operation_description("DELETE", "/api/platform/roles/123"),
            "删除平台角色"
        );
        assert_eq!(
            operation_description("DELETE", "/api/platform/menus/123"),
            "删除菜单"
        );
        assert_eq!(
            operation_description("PUT", "/api/platform/users/123"),
            "修改平台用户"
        );
    }

    #[test]
    fn openapi_covers_every_automatically_registered_platform_route() {
        use crate::shared::routes::RouteScope;
        use std::collections::BTreeSet;

        let registered = inventory::iter::<crate::shared::routes::RouteRegistration>()
            .filter(|registration| registration.scope == RouteScope::Platform)
            .map(|registration| {
                (
                    registration.path.to_string(),
                    registration.method.as_str().to_string(),
                )
            })
            .collect::<BTreeSet<_>>();
        let document = openapi_document();
        let documented = document["paths"]
            .as_object()
            .expect("OpenAPI paths 缺失")
            .iter()
            .flat_map(|(path, item)| {
                item.as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(method, _)| {
                        matches!(
                            method.as_str(),
                            "get" | "post" | "put" | "delete" | "patch" | "head" | "options"
                        )
                    })
                    .map(|(method, _)| (path.clone(), method.to_ascii_uppercase()))
            })
            .collect::<BTreeSet<_>>();

        assert_eq!(
            registered, documented,
            "自动注册路由与平台 OpenAPI 文档不一致"
        );
    }

    #[test]
    fn openapi_access_extensions_match_every_platform_registration() {
        use crate::shared::routes::RouteScope;

        let document = openapi_document();
        for registration in inventory::iter::<crate::shared::routes::RouteRegistration>() {
            if registration.scope != RouteScope::Platform {
                continue;
            }
            let operation = &document["paths"][registration.path]
                [registration.method.as_str().to_ascii_lowercase()];
            assert_eq!(operation["x-access"], registration.access.as_str());
            if let crate::shared::routes::RouteAccess::Permission(permission) = registration.access
            {
                assert_eq!(operation["x-required-permission"], permission);
            } else {
                assert!(operation["x-required-permission"].is_null());
            }
        }
    }

    #[test]
    fn all_platform_write_routes_have_descriptions() {
        for (method, path) in [
            ("POST", "/api/platform/users"),
            ("PUT", "/api/platform/users/123"),
            ("DELETE", "/api/platform/users/123"),
            ("PUT", "/api/platform/users/123/roles"),
            ("PUT", "/api/platform/users/123/password"),
            ("PUT", "/api/platform/me/password"),
            ("POST", "/api/platform/roles"),
            ("PUT", "/api/platform/roles/123"),
            ("DELETE", "/api/platform/roles/123"),
            ("POST", "/api/platform/menus"),
            ("PUT", "/api/platform/menus/123"),
            ("DELETE", "/api/platform/menus/123"),
            ("PUT", "/api/platform/roles/123/menus"),
            ("PUT", "/api/platform/scheduled-tasks/123"),
            ("POST", "/api/platform/cache/demo"),
            ("DELETE", "/api/platform/cache/demo/demo"),
            ("POST", "/api/platform/cache/counter/demo"),
        ] {
            assert!(
                !operation_description(method, path).is_empty(),
                "{method} {path} 缺少接口描述"
            );
        }
    }
}
