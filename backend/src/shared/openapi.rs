//! OpenAPI 公共增强：完整列表移除分页参数，并为缺少注释的模型字段提供统一说明。

use std::collections::BTreeSet;

use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::path::{Operation, PathItem};
use utoipa::openapi::schema::{Schema, SchemaType, Type};
use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa::openapi::{Components, Info, OpenApi, Paths, RefOr, Required, Server, Tag};
use utoipa::Modify;

use crate::shared::routes::RouteScope;

/// 将单个 handler 的 utoipa 注解注册到文档中。
pub fn register_route_document<T>(paths: &mut Paths, components: &mut Components, _handler: T)
where
    T: utoipa::Path + utoipa::__dev::SchemaReferences,
{
    paths.add_path_operation(T::path(), T::methods(), T::operation());
    let mut schemas = Vec::new();
    T::schemas(&mut schemas);
    for (name, schema) in schemas {
        components.schemas.entry(name).or_insert(schema);
    }
}

/// 根据 `#[api_route]` 注册信息构建指定端的 OpenAPI 文档。
pub fn build_scoped_openapi(scope: RouteScope, info: Info) -> OpenApi {
    let mut paths = Paths::new();
    let mut components = Components::default();
    for registration in inventory::iter::<crate::shared::routes::RouteRegistration>() {
        if registration.scope == scope {
            (registration.document)(&mut paths, &mut components);
        }
    }

    let mut openapi = OpenApi::new(info, paths);
    openapi.components = Some(components);
    let tags = openapi
        .paths
        .paths
        .values()
        .flat_map(|item| {
            [
                item.get.as_ref(),
                item.put.as_ref(),
                item.post.as_ref(),
                item.delete.as_ref(),
                item.options.as_ref(),
                item.head.as_ref(),
                item.patch.as_ref(),
                item.trace.as_ref(),
            ]
            .into_iter()
            .flatten()
        })
        .filter_map(|operation| operation.tags.as_ref())
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>();
    if !tags.is_empty() {
        openapi.tags = Some(tags.into_iter().map(Tag::new).collect());
    }

    SecurityAddon.modify(&mut openapi);
    ApiDocAddon.modify(&mut openapi);
    openapi
}

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "auth_jwt",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
    }
}

/// 平台文档；查询参数由 handler 上的 `#[query_params]` 自动生成。
pub struct ApiDocAddon;

impl Modify for ApiDocAddon {
    fn modify(&self, openapi: &mut OpenApi) {
        // 文档中的 path 不含 /api，通过 server 前缀让 Swagger 请求真实接口地址。
        openapi.servers = Some(vec![Server::new("/api")]);
        apply_route_access_metadata(openapi);

        for item in openapi.paths.paths.values_mut() {
            let full_list = item.get.as_ref().is_some_and(response_is_array);
            if let Some(operation) = item.get.as_mut() {
                if let Some(parameters) = operation.parameters.as_mut() {
                    for parameter in parameters.iter_mut() {
                        if matches!(
                            parameter.name.as_ref(),
                            "page" | "pageSize" | "sortBy" | "sortOrder" | "filters" | "keyword"
                        ) {
                            parameter.required = Required::False;
                        }
                    }
                    if full_list {
                        parameters.retain(|parameter| {
                            !matches!(parameter.name.as_ref(), "page" | "pageSize")
                        });
                    }
                }
            }
        }
        describe_model_fields(
            openapi,
            Some(crate::shared::entity_metadata::EntityScope::Platform),
        );
    }
}

/// 权限扩展直接来自路由注册表，和运行时中间件保持同一份元数据。
fn apply_route_access_metadata(openapi: &mut OpenApi) {
    for registration in inventory::iter::<crate::shared::routes::RouteRegistration>() {
        let Some(item) = openapi.paths.paths.get_mut(registration.path) else {
            continue;
        };
        let Some(operation) = operation_for_method_mut(item, registration.method.as_str()) else {
            continue;
        };
        let extensions = operation.extensions.get_or_insert_with(Extensions::default);
        extensions.insert("x-access".to_string(), registration.access.as_str().into());
        if let crate::shared::routes::RouteAccess::Permission(permission) = registration.access {
            extensions.insert("x-required-permission".to_string(), permission.into());
        } else {
            extensions.remove("x-required-permission");
        }
    }
}

fn operation_for_method_mut<'a>(item: &'a mut PathItem, method: &str) -> Option<&'a mut Operation> {
    match method {
        "GET" => item.get.as_mut(),
        "POST" => item.post.as_mut(),
        "PUT" => item.put.as_mut(),
        "DELETE" => item.delete.as_mut(),
        "PATCH" => item.patch.as_mut(),
        "HEAD" => item.head.as_mut(),
        "OPTIONS" => item.options.as_mut(),
        _ => None,
    }
}

/// 数组响应表示完整列表，不声明 page / pageSize；分页响应通常引用 `Page<T>`。
fn response_is_array(operation: &Operation) -> bool {
    let Some(RefOr::T(response)) = operation.responses.responses.get("200") else {
        return false;
    };
    let Some(schema) = response
        .content
        .get("application/json")
        .and_then(|content| content.schema.as_ref())
    else {
        return false;
    };
    matches!(schema, RefOr::T(Schema::Array(_)))
}

/// 字段名在不同模型中语义基本一致，统一兜底说明；已有 Rust doc 注释的描述不会被覆盖。
fn describe_model_fields(
    openapi: &mut OpenApi,
    scope: Option<crate::shared::entity_metadata::EntityScope>,
) {
    let Some(components) = openapi.components.as_mut() else {
        return;
    };
    for (model_name, schema) in &mut components.schemas {
        let RefOr::T(Schema::Object(object)) = schema else {
            continue;
        };
        if object.description.is_none() {
            object.description = Some(match model_name.as_str() {
                "PageQuery" => "列表统一查询参数。实际 URL 使用 camelCase 名称。".to_string(),
                "Page" => "统一分页结果：items 为当前页数据，total 为符合条件的总记录数。".to_string(),
                "DynamicFilterInfo" => {
                    "动态过滤条件 JSON。Filters 为叶子条件，Groups 可递归嵌套；Logic 同时作用于两者。"
                        .to_string()
                }
                _ => format!("{model_name} 接口数据模型"),
            });
        }
        for (field, value) in &mut object.properties {
            let RefOr::T(property) = value else {
                continue;
            };
            let Schema::Object(property) = property else {
                continue;
            };
            if property.description.is_none() {
                property.description = Some(field_description_in_scope(model_name, field, scope));
            }
            if matches!(
                field.as_str(),
                "id" | "org_id" | "role_id" | "user_id" | "menu_id" | "task_id"
            ) && property.schema_type == SchemaType::Type(Type::Integer)
            {
                property.schema_type = SchemaType::Type(Type::String);
                property.format = None;
            }
        }
    }
}

/// 实体字段优先读取 `#[column_meta]`，仅非实体或虚拟字段使用通用说明。
fn field_description_in_scope(
    model: &str,
    field: &str,
    scope: Option<crate::shared::entity_metadata::EntityScope>,
) -> String {
    if let Some(column) = crate::shared::entity_metadata::for_model_in_scope(model, scope)
        .and_then(|metadata| metadata.column(field))
    {
        if !column.comment.is_empty() {
            return column.comment.to_string();
        }
    }
    fallback_field_description(field).to_string()
}

fn fallback_field_description(field: &str) -> &'static str {
    match field {
        "id" => "雪花 ID 主键；JSON 中序列化为字符串，避免 JavaScript 精度丢失。",
        "account" => "登录或操作账号，支持用户名、邮箱或手机号。",
        "password" | "password_hash" => "密码字段；密码哈希不应返回给客户端。",
        "role_ids" => "已分配角色的雪花 ID 列表，JSON 中各项为字符串。",
        "role_names" => "已分配角色的显示名称列表。",
        "created_at" => "创建时间，数据库统一使用 UTC。",
        "updated_at" => "最后更新时间，数据库统一使用 UTC。",
        "enabled" => "是否启用；false 表示停用且不可访问。",
        "locked" => "当前是否处于登录锁定状态。",
        "locked_until" => "登录锁定到期时间；到期后会自动解除锁定，为空表示未锁定。",
        "failed_attempts" => "连续登录密码错误次数，达到阈值后触发锁定。",
        "status" => "业务状态或执行结果。",
        "message" => "结果说明或错误提示。",
        "method" => "HTTP 请求方法。",
        "path" => "请求路径。",
        "query" => "请求查询参数快照。",
        "request_body" => "请求体快照；敏感字段会由服务端脱敏。",
        "response_body" => "响应体快照；可能被截断。",
        "response_status" => "HTTP 响应状态码。",
        "duration_ms" => "请求或任务执行耗时，单位为毫秒。",
        "ip" => "客户端 IP 地址。",
        "user_agent" => "客户端 User-Agent 原始信息。",
        "browser" => "从 User-Agent 解析出的浏览器名称。",
        "os" => "从 User-Agent 解析出的操作系统名称。",
        "items" => "当前页的数据记录。",
        "total" => "符合条件的总记录数；全量查询时等于 items 长度。",
        "page" => "页码，从 1 开始；小于 1 时服务端按 1 处理。",
        "page_size" => "每页条数，默认 20，服务端限制在 1～1000；1000 表示全量返回。",
        "sort_by" => "排序字段名，必须是该接口允许的字段白名单。",
        "sort_order" => "排序方向：asc 升序，desc 降序；其他值按升序处理。",
        "filters" => "DynamicFilterInfo 的 JSON 字符串；支持 AND/OR 与任意层级分组。",
        "keyword" => "关键字模糊查询，对接口声明的名称或编码字段执行 OR contains。",
        "scope" => "数据范围：platform 平台菜单。",
        "schema_name" => "PostgreSQL Schema 名称。",
        "strategy" => "策略类型。",
        "slug" => "资源短标识，用于访问路由。",
        "description" => "接口或操作的文字说明。",
        "summary" => "操作摘要。",
        "sort" => "菜单或节点的显示排序值，数值越小越靠前。",
        "parent_id" => "父节点雪花 ID；为空表示顶级节点。",
        "perm_code" => "按钮权限码，用于前端 v-permission 与服务端授权校验。",
        "menu_type" => "菜单类型：directory 目录、menu 页面、button 按钮。",
        _ => "该模型字段的业务值。",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::entity_metadata::EntityScope;

    #[test]
    fn scoped_documents_auto_collect_schemas_and_resolve_references() {
        std::thread::Builder::new()
            .name("openapi-auto-collection-test".to_string())
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let required_schemas: &[&str] = &[
                    "PageQuery",
                    "DictionaryQuery",
                    "CacheDemoQuery",
                    "LogQuery",
                    "TranslationQuery",
                    "BatchTranslationQuery",
                    "MenuScopeQuery",
                    "PermissionCatalogQuery",
                ];
                let document = build_scoped_openapi(RouteScope::Platform, Info::new("test", "1"));
                let value = serde_json::to_value(document).expect("OpenAPI 序列化失败");
                let schemas = value["components"]["schemas"]
                    .as_object()
                    .expect("OpenAPI components.schemas 缺失");
                for name in required_schemas {
                    assert!(
                        schemas.contains_key(*name),
                        "Platform 缺少自动收集的 {name}"
                    );
                }

                let mut references = std::collections::BTreeSet::new();
                collect_schema_references(&value, &mut references);
                for reference in references {
                    assert!(
                        schemas.contains_key(&reference),
                        "Platform 存在未解析的 Schema 引用：{reference}"
                    );
                }
            })
            .expect("failed to start OpenAPI test thread")
            .join()
            .expect("OpenAPI test thread panicked");
    }

    fn collect_schema_references(
        value: &serde_json::Value,
        references: &mut std::collections::BTreeSet<String>,
    ) {
        match value {
            serde_json::Value::Object(object) => {
                if let Some(reference) = object.get("$ref").and_then(|value| value.as_str()) {
                    if let Some(name) = reference.strip_prefix("#/components/schemas/") {
                        references.insert(name.to_string());
                    }
                }
                for child in object.values() {
                    collect_schema_references(child, references);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    collect_schema_references(item, references);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn route_access_extensions_match_registration_metadata() {
        let mut openapi = OpenApi::new(
            utoipa::openapi::Info::new("test", "1"),
            utoipa::openapi::Paths::new(),
        );
        let mut item = PathItem::new(utoipa::openapi::HttpMethod::Get, Operation::new());
        item.post = Some(Operation::new());
        openapi.paths.paths.insert("/platform/roles".into(), item);
        apply_route_access_metadata(&mut openapi);
        let item = &openapi.paths.paths["/platform/roles"];
        assert_eq!(
            item.get.as_ref().unwrap().extensions.as_ref().unwrap()["x-required-permission"],
            "role:read"
        );
        assert_eq!(
            item.post.as_ref().unwrap().extensions.as_ref().unwrap()["x-required-permission"],
            "role:manage"
        );
    }

    #[test]
    fn entity_field_description_comes_from_column_meta() {
        assert_eq!(
            field_description_in_scope(
                "PlatformUserResponse",
                "org_id",
                Some(EntityScope::Platform)
            ),
            "所属部门 ID"
        );
        assert_eq!(
            field_description_in_scope("MenuView", "path", Some(EntityScope::Platform)),
            "前端路由路径"
        );
    }

    #[test]
    fn virtual_and_non_entity_fields_keep_fallback_description() {
        assert_eq!(
            field_description_in_scope(
                "PlatformUserResponse",
                "role_ids",
                Some(EntityScope::Platform)
            ),
            "已分配角色的雪花 ID 列表，JSON 中各项为字符串。"
        );
        assert_eq!(
            field_description_in_scope("LoginRequest", "account", None),
            "登录或操作账号，支持用户名、邮箱或手机号。"
        );
    }
}
