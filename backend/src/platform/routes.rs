//! 平台 HTTP 路由。业务按 modules/<domain> 组织，URL 与响应信封保持不变。

use axum::extract::Query;
use axum::http::header;
use axum::response::{Html, IntoResponse, Json};
use serde::Deserialize;

pub(crate) use crate::platform::openapi::operation_description;

pub async fn openapi_json() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json;charset=utf-8")],
        Json(crate::platform::openapi::platform_openapi()),
    )
}

#[derive(Debug, Deserialize)]
pub struct UiQuery {
    pub group: Option<String>,
}

pub async fn swagger_ui_index(Query(q): Query<UiQuery>) -> Html<String> {
    // group 查询参数仅为兼容旧 Swagger 链接保留；平台端只提供一份 platform 文档。
    let _group = q.group;
    let html = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
    <meta charset="UTF-8">
    <title>Swagger UI</title>
    <link rel="stylesheet" type="text/css" href="https://unpkg.com/swagger-ui-dist@5.17.14/swagger-ui.css">
    <link rel="icon" type="image/png" href="https://unpkg.com/swagger-ui-dist@5.17.14/favicon-32x32.png" sizes="32x32">
    <link rel="icon" type="image/png" href="https://unpkg.com/swagger-ui-dist@5.17.14/favicon-16x16.png" sizes="16x16">
</head>
<body>
    <div id="swagger-ui"></div>
    <script src="https://unpkg.com/swagger-ui-dist@5.17.14/swagger-ui-bundle.js" charset="utf-8"></script>
    <script src="https://unpkg.com/swagger-ui-dist@5.17.14/swagger-ui-standalone-preset.js" charset="utf-8"></script>
    <script>
    window.ui = SwaggerUIBundle({
        urls: [
            {url: "/api-docs/platform.json", name: "Platform API"}
        ],
        "urls.primaryName": "Platform API",
        dom_id: "#swagger-ui",
        deepLinking: true,
        configUrl: null,
        presets: [SwaggerUIBundle.presets.apis, SwaggerUIStandalonePreset],
        layout: "StandaloneLayout"
    });
    </script>
</body>
</html>
"##;
    Html(html.to_string())
}
