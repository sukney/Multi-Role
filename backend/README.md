# AxBoot 框架

Axum + SeaORM 的通用后台服务框架：自动注册路由、按实体元数据自动建表、开箱即用的权限/审计/调度/消息/文件能力。框架只保留基础能力，不含任何具体业务。

从 `site/rust-api` 抽取而来，剔除了堆场、过磅、停车等全部业务模块，保留并加固了可复用的平台底座。

配套前端在 `../frontend`（Vue 3 + Vite + Element Plus，源码同样剔除了业务页面），见 `../frontend/README.md`。

## 内置能力

| 能力 | 说明 | 代码位置 |
| --- | --- | --- |
| 认证与会话 | JWT 登录、登录失败锁定、修改/重置密码、Argon2id 密码哈希 | `platform/modules/base/identity` |
| 用户与组织 | 平台用户、部门树、用户归属部门、部门数据范围 | `base/identity`、`base/organization` |
| 授权 | 角色、菜单、按钮权限码、路由级权限校验、权限目录 | `base/authorization`、`shared/permissions` |
| 审计 | 登录日志、操作日志（含字段级前后值、脱敏）、系统错误日志 | `base/audit`、`shared/middleware/operation_log` |
| 定时任务 | 进程内 cron 调度、执行历史、内置任务注册表 | `base/scheduler`、`shared/scheduler` |
| 系统设置 | JSON 配置分品类存取，敏感字段 AES-GCM 加密 | `shared/settings`、`base/settings` |
| 数据字典 | 字典类型/字典项，TypeScript 字典文件导出 | `shared/dictionary`、`base/dictionary` |
| 多语言 | 数据库翻译项、请求语言协商、AI 兼容接口批量翻译 | `shared/i18n`、`shared/translation` |
| 文件存储 | 本地与 S3 兼容对象存储、分片上传签名、软删除与回收 | `shared/storage`、`base/file` |
| 消息中心 | 站内信 + 邮件/企微/钉钉/短信/Webhook/小程序订阅消息，模板、投递重试、WebSocket 实时推送 | `shared/message`、`base/message` |
| 表格导入导出 | 基于实体元数据的 CSV/XLSX 导出、导入模板、分批导入校验 | `shared/grid` |
| 建表与迁移 | 实体宏自动 DDL（含分区、索引、注释），幂等种子数据 | `shared/auto_schema`、`shared/table_schema`、`migration` |
| 接口文档 | 按 scope 聚合的 OpenAPI，Swagger UI 直连 CDN，路由与文档一致性测试 | `shared/openapi`、`platform/openapi` |
| 缓存 | 内存/Redis 双后端，Redis 故障自动降级直读数据库 | `shared/cache` |
| ID | 雪花 ID、`i64` 以字符串返回前端（防精度丢失） | `shared/idgen`、`shared/id_json` |

## 目录结构

```
AxBoot/
├── api-macro/            # #[api_route] / #[query_params] / #[ValidateRequest] 过程宏
├── entity-meta/          # #[table_meta] / #[model_meta] / #[column_meta] 过程宏
├── src/
│   ├── main.rs           # 启动流程、中间件装配
│   ├── routes.rs         # 顶层路由（平台 API、OpenAPI、i18n）
│   ├── migration/        # 幂等种子数据：管理员、菜单、按钮、设置、字典、定时任务
│   ├── platform/
│   │   ├── context.rs    # 请求上下文：当前用户、角色、权限、数据范围
│   │   ├── grid_api.rs   # 用户/角色/部门/菜单导入导出
│   │   ├── openapi.rs    # 平台 OpenAPI 文档与 Swagger UI
│   │   └── modules/
│   │       └── base/     # audit / authorization / cache / dictionary / file /
│   │                     # identity / message / organization / scheduler / settings / translation
│   └── shared/           # 基础设施：auth、cache、config、db、errors、grid、i18n、
│                         # message、openapi、password、query、response、routes、
│                         # scheduler、settings、storage、table_schema、translation …
├── deploy/               # start.sh、systemd 单元
├── Dockerfile            # musl 静态构建 + runtime 镜像
└── .env.example
```

## 快速开始

```bash
# 1. 准备数据库（需要 PostgreSQL 14+）
createdb axboot

# 2. 配置
cp .env.example .env
#    修改 DATABASE_URL / PLATFORM_JWT_SECRET / MESSAGE_ENCRYPTION_KEY

# 3. 启动（首次启动会自动建表并写入种子数据）
cargo run

# 4. 打开文档
#    http://127.0.0.1:6010/swagger-ui
#    http://127.0.0.1:6010/api-docs/platform.json
```

初始管理员：`admin` / `admin123`（首次登录后请立即修改，密码以 Argon2id 存储）。

## 核心机制

**路由即注册**：`#[api_route(get, path = "/platform/users", permission = "user:read", ...)]` 会同时完成三件事——注册到 Axum、进 OpenAPI 文档、绑定按钮权限码。启动时 `validate_routes()` 校验路径合法性、权限码格式与重复路由。

**实体即表结构**：`#[table_meta(...)]` + `#[column_meta(...)]` 在编译期生成列元数据，`shared::auto_schema` 在启动时按元数据建表/补列/补索引/维护分区；同一份元数据驱动表格导入导出、动态过滤白名单与接口文档字段说明。

**统一响应与错误**：所有接口返回统一信封；业务错误用 `AppError`（`Validation` / `NotFound` / `Forbidden` / `Internal` 等），`Internal` 只对客户端返回通用文案，详细信息进错误日志并带堆栈。

**数据范围**：`DataAccess` 描述当前用户可见的部门集合，配合 `data_access_user_condition!` 宏自动把范围条件拼进查询。框架默认按部门隔离，业务若需别的隔离维度（如站点、货主），在自己的 service 里扩展。

## 新增业务模块

以「订单」为例，全程不需要写迁移 SQL：

```text
src/platform/modules/business/
└── order/
    ├── mod.rs      # pub mod api; pub mod models; pub mod service;
    ├── models.rs   # #[table_meta] + DeriveEntityModel
    ├── service.rs  # 事务、校验、审计
    └── api.rs      # #[api_route] 处理函数
```

1. 建表：`models.rs` 用 `#[table_meta(table_comment = "订单", label = "订单", scope = "platform", resource = "orders", keyword = [...])]` 标注实体，列上加 `#[column_meta(...)]`。启动后 `auto_schema` 自动建表。
2. 路由：`api.rs` 里每个处理函数加 `#[api_route(get/post/put/delete, path = "/platform/orders", permission = "order:read", summary = "...")]`。
3. 权限码：在 `migration/menu_features.rs` 的 `BUTTON_MENUS` 里给页面加按钮项（如 `order:create` / `order:read`）。
4. 菜单：在 `migration/menus.rs` 的 `PLATFORM_MENU_SEEDS` 里加一条 `seed!(...)`，父目录指向已有 dir 或新建 dir。
5. 注册模块：`platform/modules/business/mod.rs` 与 `platform/modules/mod.rs` 里 `pub mod business; pub mod order;`。
6. 周期任务（可选）：`shared/scheduler.rs` 的 `BUILTIN_JOBS` 加一行，再在 `dispatch` 加对应分支。
7. 种子数据（可选）：`migration/` 下新增幂等文件，并在 `migration.rs` 的 `seed_public_data_inner` 中调用。
8. 跑 `cargo test`：路由/文档一致性、菜单 code 唯一性、按钮父菜单存在性等测试会自动覆盖新模块。

## 部署

```bash
# 单文件二进制
cargo build --release            # 产物 target/release/axboot

# Docker（musl 静态构建）
docker build --target runtime -t axboot:latest .

# systemd
cp deploy/axboot.service /etc/systemd/system/
systemctl enable --now axboot
```

多实例部署注意：`ID_WORKER_ID` 必须各不相同；缓存切 `CACHE_BACKEND=redis`；`SYNC_PLATFORM_SCHEMA_ON_START` 建议只在发布窗口打开一台。

## 框架边界

- 不含任何业务实体、业务菜单、业务定时任务与业务 SQL。
- 消息中心内置的收件主体只有平台用户；接自有账号体系时扩展 `shared/message/service.rs::resolve_targets` 与 `list_recipient_options`。
- 框架默认单库单 schema（`public`）承载所有表；多租户可按业务需要在外层扩展。
- 已验证：`cargo test` 全绿（242 项，含 5 项需真实 PostgreSQL 的验收用例默认忽略）。未连接真实 PostgreSQL 做过启动验证，首次运行请留意建表日志。