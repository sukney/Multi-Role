//! 统一响应信封与请求体抽取器
//!
//! 所有 HTTP 响应统一为 `{ code, msg, data }`：
//! - 成功：`code = 0`、`msg = "ok"`、`data = <payload>`，HTTP 200。
//! - 错误：`code = <HTTP 状态>`、`msg = 中文友好提示`、`data = null`，HTTP 保留语义状态码。
//!
//! 语义状态码保留在前端很关键：axios 依赖 401/403 等 HTTP 状态做跳登录 / 无权限分流，
//! 因此错误响应不能一律塌缩成 HTTP 200。

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Query, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::shared::errors::{AppError, AppResult};

/// 统一响应信封。
#[derive(Serialize)]
pub struct ApiResponse<T> {
    pub code: i32,
    pub msg: String,
    pub data: T,
}

impl<T: Serialize> ApiResponse<T> {
    /// 成功响应：`{ 0, "ok", data }`，HTTP 200。
    pub fn ok(data: T) -> Self {
        Self {
            code: 0,
            msg: "ok".to_string(),
            data,
        }
    }

    /// 带自定义提示的成功响应。
    #[allow(dead_code)] // 框架公共 API：业务侧常用
    pub fn ok_msg(data: T, msg: impl Into<String>) -> Self {
        Self {
            code: 0,
            msg: msg.into(),
            data,
        }
    }
}

impl ApiResponse<serde_json::Value> {
    /// 无返回值的成功响应（给 `()` 端点）：`{ 0, "ok", null }`。
    pub fn empty() -> Self {
        Self {
            code: 0,
            msg: "ok".to_string(),
            data: serde_json::Value::Null,
        }
    }

    /// 错误响应体：`{ code, msg, null }`（HTTP 状态由调用方 [`error_response`] 决定）。
    pub fn err(code: i32, msg: impl Into<String>) -> Self {
        Self {
            code,
            msg: msg.into(),
            data: serde_json::Value::Null,
        }
    }
}

/// 写操作的数据库快照，由 handler 在变更前或变更后收集。
///
/// 快照随 Response extensions 传给日志中间件，避免中间件再次查询数据库，
/// 也保证记录的是本次操作实际基于的值。敏感字段不会进入快照。
#[derive(Clone, Debug, Default)]
pub struct OperationAudit {
    pub before: serde_json::Map<String, serde_json::Value>,
    pub after: serde_json::Map<String, serde_json::Value>,
}

impl OperationAudit {
    pub fn between<T, U>(before: &T, after: &U) -> Self
    where
        T: Serialize,
        U: Serialize,
    {
        Self {
            before: audit_fields(before),
            after: audit_fields(after),
        }
    }

    /// 记录删除前的实体快照，after 为空表示记录已不存在。
    pub fn deleted<T: Serialize>(value: &T) -> Self {
        Self {
            before: audit_fields(value),
            after: serde_json::Map::new(),
        }
    }

    /// 补充不在实体模型中的关联字段（如角色 ID）。
    pub fn with_field(
        mut self,
        key: &str,
        before: serde_json::Value,
        after: serde_json::Value,
    ) -> Self {
        if !is_sensitive_field(key) {
            self.before.insert(key.to_string(), before);
            self.after.insert(key.to_string(), after);
        }
        self
    }

    /// 写入调用方已经脱敏的审计占位值（目前用于密码变更状态）。
    /// 原始 password / password_hash 不得通过此方法写入。
    pub fn with_safe_field(
        mut self,
        key: &str,
        before: serde_json::Value,
        after: serde_json::Value,
    ) -> Self {
        self.before.insert(key.to_string(), before);
        self.after.insert(key.to_string(), after);
        self
    }
}

fn audit_fields<T: Serialize>(value: &T) -> serde_json::Map<String, serde_json::Value> {
    let mut fields = serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    fields.retain(|key, _| !is_sensitive_field(key));
    fields
}

fn is_sensitive_field(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "password" | "password_hash" | "token" | "secret"
    )
}

/// 保持原响应信封不变，仅附加内部审计快照，不返回给客户端。
pub struct AuditedResponse<T>(pub ApiResponse<T>, pub OperationAudit);

impl<T: Serialize> IntoResponse for AuditedResponse<T> {
    fn into_response(self) -> Response {
        let mut response = self.0.into_response();
        response.extensions_mut().insert(self.1);
        response
    }
}

/// 成功响应走 HTTP 200 + 信封体。
impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (StatusCode::OK, Json(self)).into_response()
    }
}

/// 构造一个带语义 HTTP 状态的错误响应（信封体，data=null）。
/// 供 AppError、fallback、panic 兜底复用。
pub fn error_response(status: StatusCode, code: i32, msg: impl Into<String>) -> Response {
    let body = ApiResponse::err(code, msg);
    (status, Json(body)).into_response()
}

/// 未知路由兜底（404）：返回统一信封而非空体。
pub async fn not_found_handler() -> Response {
    error_response(StatusCode::NOT_FOUND, 404, "接口不存在")
}

/// 请求参数校验入口。
///
/// `AppJson` / `AppQuery` 会在反序列化成功后、进入 handler 前调用该方法。
/// 没有额外约束的 DTO 使用默认空实现即可。
pub trait ValidateRequest {
    fn validate_request(&self) -> AppResult<()> {
        Ok(())
    }
}

/// 请求体 JSON 抽取器：把 axum 的 `Json` 拒绝归一成 AppError，从而走统一信封。
pub struct AppJson<T>(pub T);

impl<T, S> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned + ValidateRequest,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|error| AppError::Validation(json_rejection_message(error)))?;
        value.validate_request()?;
        Ok(AppJson(value))
    }
}

impl<T> std::ops::Deref for AppJson<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// 查询参数抽取器：把 axum 的 `Query` 拒绝归一成 AppError。
pub struct AppQuery<T>(pub T);

impl<T, S> FromRequestParts<S> for AppQuery<T>
where
    T: DeserializeOwned + ValidateRequest,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(value) = Query::<T>::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::Validation("查询参数格式错误，请检查请求数据".to_string()))?;
        value.validate_request()?;
        Ok(AppQuery(value))
    }
}

impl<T> std::ops::Deref for AppQuery<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

fn json_rejection_message(error: JsonRejection) -> String {
    match error {
        JsonRejection::JsonDataError(error) => json_data_error_message(&error),
        JsonRejection::JsonSyntaxError(_) => "请求体格式错误".to_string(),
        JsonRejection::MissingJsonContentType(_) => {
            "请使用 Content-Type: application/json".to_string()
        }
        JsonRejection::BytesRejection(_) => "读取请求体失败".to_string(),
        _ => "请求体处理失败".to_string(),
    }
}

fn json_data_error_message(error: &axum::extract::rejection::JsonDataError) -> String {
    let text = error.body_text();
    if let Some(field) = missing_field(&text) {
        return format!("{}不能为空", field_label(&field));
    }
    "参数格式错误，请检查请求数据".to_string()
}

fn missing_field(text: &str) -> Option<String> {
    const PREFIX: &str = "missing field `";
    let start = text.find(PREFIX)? + PREFIX.len();
    let end = start + text[start..].find('`')?;
    Some(text[start..end].to_string())
}

fn field_label(field: &str) -> &str {
    match field {
        "account" => "账号",
        "password" => "密码",
        "username" => "用户名",
        "email" => "邮箱",
        "phone" => "手机号",
        "name" => "名称",
        "code" => "编码",
        "slug" => "标识",
        "strategy" => "隔离策略",
        "schema_name" => "Schema 名称",
        "cron" => "cron 表达式",
        "source_text" => "翻译原文",
        "translated_text" => "译文",
        "config" => "配置",
        "type_id" => "字典类型",
        "value" => "字典值",
        "label" => "字典标签",
        _ => field,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::body::Body;
    use axum::http::Request;
    use serde::Deserialize;
    use serde_json::json;

    #[derive(Debug, Deserialize)]
    struct TestRequest {
        account: String,
    }

    impl ValidateRequest for TestRequest {
        fn validate_request(&self) -> AppResult<()> {
            if self.account.trim().is_empty() {
                return Err(AppError::Validation("账号不能为空".to_string()));
            }
            Ok(())
        }
    }

    #[derive(Debug, Deserialize, axboot_api_macro::ValidateRequest)]
    struct SchemaValidatedRequest {
        /// 编码
        #[schema(min_length = 2, max_length = 4)]
        code: String,
        /// 标签
        #[schema(min_length = 1, max_length = 3)]
        label: Option<String>,
        /// 标识
        #[schema(min_items = 1, max_items = 2)]
        ids: Vec<i64>,
    }

    #[derive(Debug, Deserialize, axboot_api_macro::ValidateRequest)]
    #[validate_request(manual)]
    struct ManualValidatedRequest {
        /// 查询编码
        #[param(max_length = 4)]
        code: String,
        /// 关联标识
        #[serde(default)]
        #[schema(min_items = 1)]
        ids: Vec<i64>,
    }

    impl ValidateRequest for ManualValidatedRequest {
        fn validate_request(&self) -> AppResult<()> {
            self.validate_schema()?;
            if self.code == "stop" {
                return Err(AppError::Validation("编码已停用".to_string()));
            }
            Ok(())
        }
    }

    fn json_request(body: &str) -> Request<Body> {
        Request::builder()
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn validation_message(error: AppError) -> String {
        match error {
            AppError::Validation(message) => message,
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn appjson_missing_field_returns_chinese_validation_error() {
        let error = AppJson::<TestRequest>::from_request(json_request(r#"{}"#), &())
            .await
            .err()
            .expect("missing account must fail validation");
        assert_eq!(validation_message(error), "账号不能为空");
    }

    #[tokio::test]
    async fn appjson_runs_dto_validation_before_handler() {
        let error = AppJson::<TestRequest>::from_request(json_request(r#"{"account":"   "}"#), &())
            .await
            .err()
            .expect("blank account must fail validation");
        assert_eq!(validation_message(error), "账号不能为空");
    }

    #[tokio::test]
    async fn appjson_type_error_is_validation_error() {
        let error = AppJson::<TestRequest>::from_request(json_request(r#"{"account":123}"#), &())
            .await
            .err()
            .expect("wrong account type must fail validation");
        assert_eq!(validation_message(error), "参数格式错误，请检查请求数据");
    }

    #[tokio::test]
    async fn appjson_syntax_error_keeps_json_message() {
        let error = AppJson::<TestRequest>::from_request(json_request("{"), &())
            .await
            .err()
            .expect("invalid JSON must fail");
        assert_eq!(validation_message(error), "请求体格式错误");
    }

    #[tokio::test]
    async fn appquery_type_error_is_validation_error() {
        let request = Request::builder()
            .uri("/?page=not-a-number")
            .body(Body::empty())
            .unwrap();
        let (mut parts, _) = request.into_parts();
        let error =
            AppQuery::<crate::shared::query::PageQuery>::from_request_parts(&mut parts, &())
                .await
                .err()
                .expect("invalid page must fail validation");
        assert_eq!(
            validation_message(error),
            "查询参数格式错误，请检查请求数据"
        );
    }

    #[tokio::test]
    async fn appjson_validates_platform_dto() {
        let missing = AppJson::<crate::shared::storage::service::RenameFileRequest>::from_request(
            json_request(r#"{"name":""}"#),
            &(),
        )
        .await
        .err()
        .expect("empty file name must fail validation");
        assert!(!validation_message(missing).is_empty());
    }

    #[tokio::test]
    async fn schema_derive_enforces_length_and_item_constraints() {
        let request: SchemaValidatedRequest = serde_json::from_value(json!({
            "code": "a",
            "label": "toolong",
            "ids": []
        }))
        .unwrap();
        assert_eq!(
            validation_message(request.validate_request().unwrap_err()),
            "编码长度不能少于 2 个字符"
        );

        let request: SchemaValidatedRequest = serde_json::from_value(json!({
            "code": "ok",
            "label": "toolong",
            "ids": []
        }))
        .unwrap();
        assert_eq!(
            validation_message(request.validate_request().unwrap_err()),
            "标签长度不能超过 3 个字符"
        );

        let request: SchemaValidatedRequest = serde_json::from_value(json!({
            "code": "ok",
            "ids": []
        }))
        .unwrap();
        assert_eq!(
            validation_message(request.validate_request().unwrap_err()),
            "标识至少需要 1 项"
        );
    }

    #[tokio::test]
    async fn appquery_enforces_param_length_constraints() {
        let request = Request::builder()
            .uri("/?code=toolong")
            .body(Body::empty())
            .unwrap();
        let (mut parts, _) = request.into_parts();
        let error = AppQuery::<ManualValidatedRequest>::from_request_parts(&mut parts, &())
            .await
            .err()
            .expect("overlong query parameter must fail validation");
        assert_eq!(validation_message(error), "查询编码长度不能超过 4 个字符");
    }

    #[tokio::test]
    async fn manual_validation_combines_schema_and_business_checks() {
        let request: ManualValidatedRequest =
            serde_json::from_value(json!({"code": "stop", "ids": [1]})).unwrap();
        assert_eq!(
            validation_message(request.validate_request().unwrap_err()),
            "编码已停用"
        );

        let request: ManualValidatedRequest =
            serde_json::from_value(json!({"code": "ok", "ids": []})).unwrap();
        assert_eq!(
            validation_message(request.validate_request().unwrap_err()),
            "关联标识至少需要 1 项"
        );
    }

    #[tokio::test]
    async fn deleted_audit_keeps_safe_before_fields_only() {
        let audit = OperationAudit::deleted(&json!({
            "id": 1,
            "username": "alice",
            "password_hash": "old-secret"
        }));

        assert_eq!(audit.before["username"], json!("alice"));
        assert!(!audit.before.contains_key("password_hash"));
        assert!(audit.after.is_empty());
    }

    #[tokio::test]
    async fn audited_response_keeps_audit_internal_and_body_unchanged() {
        let audit = OperationAudit::between(
            &json!({"email": "old@example.com", "password_hash": "old-secret"}),
            &json!({"email": "new@example.com", "password_hash": "new-secret"}),
        );
        let response = AuditedResponse(ApiResponse::ok(json!({"id": 1})), audit).into_response();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .extensions()
                .get::<OperationAudit>()
                .map(|audit| audit.after["email"].clone()),
            Some(json!("new@example.com"))
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["data"], json!({"id": 1}));
        assert!(body.get("before").is_none());
        assert!(body.get("after").is_none());
        assert!(!body.to_string().contains("secret"));
    }
}
