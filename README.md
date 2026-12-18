# AxBoot

**AxBoot = Axum + Boot：把 Spring Boot 那套"开箱即用"的约定搬进 Rust 生态——`cargo run` 起服务，表结构、权限、审计、任务、文件、消息全部就位，业务只写业务。**

中文 · [English](#english)

**在线体验**：<https://axboot.pqcloud.top>　·　**微信**：`xongzi`

[![Live Demo](https://img.shields.io/badge/Demo-axboot.pqcloud.top-brightgreen)](https://axboot.pqcloud.top/)
![Rust](https://img.shields.io/badge/Rust-2021-000000?logo=rust&logoColor=white)
![Axum](https://img.shields.io/badge/Axum-0.8-1f6feb)
![SeaORM](https://img.shields.io/badge/SeaORM-2-0b6e99)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-14%2B-336791?logo=postgresql&logoColor=white)
![Vue](https://img.shields.io/badge/Vue-3.5-42b883?logo=vue.js&logoColor=white)
![Vite](https://img.shields.io/badge/Vite-8-646cff?logo=vite&logoColor=white)
![License](https://img.shields.io/badge/License-MIT-3da639)

AxBoot 由一套已上线的生产系统后台抽离而来：去掉堆场、过磅、停车等全部业务模块，只保留并加固可复用的平台底座。后端是 Axum + SeaORM，前端是 Vue 3 + Vite + Element Plus（布局与主题内核取自 Vben Admin 5）。

它的取向很明确：**约定优于配置，元数据驱动**——这正是名字里 Boot 的那一半。一个 `#[api_route]` 宏同时完成路由注册、OpenAPI 文档和按钮权限绑定；一个 `#[table_meta]` 宏同时驱动建表、动态过滤白名单、导入导出模板和接口字段说明。新增一个业务模块，不需要写一行建表 SQL。

## 名字的由来

`AxBoot` = **Ax**um + **Boot**。前半是底座：Axum、Tower、SeaORM、utoipa、tokio-cron-scheduler 组成的 Rust Web 生态；后半是目标：像 Spring Boot 那样，装配交给框架，业务只写业务。

| Spring Boot 里的东西 | AxBoot 里的对应物 |
| --- | --- |
| `spring-boot-starter-web` | Axum 0.8 + Tower 中间件链，路由由 `#[api_route]` 自动注册 |
| 自动配置 / 条件装配 | 启动时按 `inventory` 登记的实体与路由元数据装配：建表、挂路由、出文档 |
| `application.yml` + `@ConfigurationProperties` | `.env` + 系统设置表（分品类 JSON，敏感字段 AES-GCM 加密） |
| Spring Security + 方法级权限 | 路由级权限中间件 + 按钮权限码（`permission = "order:read"`） |
| Flyway / Liquibase | `#[table_meta]` + `auto_schema`：建表、补列、补索引、维护分区，配幂等种子 |
| Actuator 的运维端点 | 登录 / 操作 / 错误三类审计日志、缓存自检页，管理端直接可查 |
| 一堆 `starter` 依赖 | `platform/modules/base` 下的内置模块，按需 `pub mod` 引入 |

一句话：**Rust 的性能，Boot 的装配手感。** 没有 XML、没有手写迁移清单，也没有"先跑一遍 SQL 脚本"这一步。

和"下载一套后台模板再改"不同，AxBoot 是运行时框架而不是代码生成器：依赖装进来、模块 `pub mod` 进来就参与装配，升级框架不用重新生成一遍代码。

---

## 特性

### 后端

| 能力 | 说明 |
| --- | --- |
| 认证与会话 | JWT 登录、Argon2id 密码哈希、登录失败锁定、修改/重置密码 |
| 用户与组织 | 平台用户、任意层级部门树、用户归属部门、部门数据范围 |
| 授权 | 角色、菜单树、按钮权限码、路由级权限校验、权限目录 |
| 审计 | 登录日志、操作日志（字段级前后值、敏感字段脱敏）、系统错误日志（含堆栈） |
| 定时任务 | 进程内 cron 调度（`tokio-cron-scheduler` + `croner` 统一校验）、执行历史、内置任务注册表 |
| 系统设置 | 按分类存取 JSON 配置，敏感字段 AES-GCM 加密落库 |
| 数据字典 | 字典类型 / 字典项，可导出 TypeScript 字典文件 |
| 多语言 | 数据库翻译项、请求语言协商、缺失项走 AI 兼容接口批量翻译 |
| 文件存储 | 本地磁盘与 S3 兼容对象存储、大文件分片上传、软删除与回收 |
| 消息中心 | 站内信 + WebSocket 实时推送；企业微信 / 钉钉机器人、短信、小程序订阅消息；模板、投递重试、投递记录 |
| 导入导出 | 基于实体元数据的 CSV / XLSX 导出、导入模板生成、分批校验导入 |
| 建表与迁移 | 实体宏生成 DDL（列、索引、注释、分区），幂等种子数据 |
| 接口文档 | 按 scope 聚合的 OpenAPI、Swagger UI、路由与文档一致性测试 |
| 缓存 | `memory` / `redis` / `disabled` 三种后端，Redis 故障自动降级直读数据库 |
| 分布式 ID | 雪花 ID，`i64` 主键以字符串返回前端，避免 JS 精度丢失 |

### 前端

- **应用壳**：Vben Admin 5 的布局、主题、多标签、偏好设置与 i18n，外层是 AxBoot 自己的登录态、动态菜单路由和权限指令。
- **统一表格 `DataTable`**：服务端分页与排序、任意嵌套 AND/OR 筛选分组、列显隐与列宽持久化、CSV/XLSX 导入导出。
- **权限**：`v-permission="'user:manage'"` 指令，权限码由后端菜单表下发，超管码 `*` 直接放行。
- **中英双语**：菜单标题、页面文案、表格列名与筛选项即时切换，业务数据不被强制翻译。
- **自带页面**：仪表盘、用户 / 角色 / 菜单 / 部门、站内消息与公告 / 模板 / 投递记录、系统设置、数据字典、文案翻译、定时任务、文件管理、缓存自检、登录 / 操作 / 错误日志。

---

## 技术栈

| 层级 | 技术 |
| --- | --- |
| 后端 | Rust 2021、Axum 0.8、Tokio、Tower |
| 数据访问 | SeaORM 2、sqlx 0.9、PostgreSQL 14+ |
| 认证与加密 | jsonwebtoken 9、argon2、aes-gcm |
| API 文档 | utoipa 5、Swagger UI |
| 定时任务 | tokio-cron-scheduler、croner |
| 缓存 | 进程内内存缓存（TTL 上限 1 万条）、redis-rs |
| 前端 | Vue 3.5、TypeScript、Vite 8、Vue Router、Pinia |
| UI | Element Plus、Vben Admin 5 内核、Tailwind CSS |
| 工程 | Cargo workspace、pnpm workspace、Docker（musl 静态构建）、systemd |

---

## 架构

```text
┌──────────────── 浏览器 ────────────────┐
│ platform-web  Vue 3 + Vben 5           │  开发 :6011  生产 /admin/
└───────────────────┬────────────────────┘
                    │ /api  ·  Bearer JWT  ·  X-Language
┌───────────────────▼────────────────────┐
│ AxBoot API  Axum 0.8  :6010            │
│  ├ 路由级权限中间件（permission 码）    │
│  ├ 操作日志 / 错误日志中间件            │
│  ├ i18n 中间件（按请求语言翻译响应）     │
│  ├ 进程内 cron 调度器                   │
│  ├ 对象存储（本地 / S3 兼容）           │
│  └ WebSocket 站内消息推送               │
└──────┬──────────────────────┬──────────┘
       │                      │
 PostgreSQL 14+          Redis（可选，多实例共享缓存）
 public schema
```

框架默认**单库单 schema**（`public`）承载全部平台表与业务表。需要多租户隔离（独立 Schema 或 `tenant_id` 列）时，在自己的项目里扩展数据源与中间件，内核不需要改。

---

## 目录结构

```text
AxBoot/
├── backend/                      # Rust API 服务（Cargo workspace）
│   ├── api-macro/                # #[api_route] / #[query_params] / #[skip_operation_log]
│   ├── entity-meta/              # #[table_meta] / #[column_meta] 实体元数据宏
│   ├── deploy/                   # start.sh、systemd 单元
│   ├── src/
│   │   ├── main.rs               # 启动流程与中间件装配
│   │   ├── routes.rs             # 顶层路由、404 兜底
│   │   ├── migration.rs          # 幂等种子数据入口
│   │   ├── migration/            # 管理员、菜单、按钮权限、设置、字典、内置任务
│   │   ├── platform/             # 平台端：请求上下文、模块、OpenAPI
│   │   │   └── modules/base/     # identity / organization / authorization / audit
│   │   │                         # scheduler / settings / dictionary / translation
│   │   │                         # file / message / cache
│   │   └── shared/               # 基础设施：auth、db、query、response、errors、
│   │                             # auto_schema、grid、storage、message、openapi …
│   ├── Dockerfile                # musl 静态构建 + runtime 镜像
│   └── .env.example
└── frontend/                     # 前端（pnpm workspace）
    ├── platform-web/             # 管理端应用，开发端口 6011，生产 base=/admin/
    │   └── src/
    │       ├── app.ts            # 登录态装配、页面目录、菜单路径映射
    │       ├── api/modules/      # 框架自带接口
    │       └── views/base/       # 框架自带页面
    └── shared/                   # @axboot/frontend-shared：组件、工具、i18n、Vben 5 内核
        └── src/components/       # DataTable、SelectTable、FileManager、SettingsPanel …
```

---

## 快速开始

建库 → 起后端 → 起前端，没有第四步。

### 环境要求

- Rust stable 与 Cargo
- PostgreSQL 14 或更高版本（账号需具备建表权限）
- Node.js ≥ 20.19 或 ≥ 22.12，pnpm
- 可选：Docker / Docker Compose

### 1. 后端

```bash
cd backend
cp .env.example .env

# 至少修改：
#   DATABASE_URL            数据库连接串
#   PLATFORM_JWT_SECRET     JWT 签名密钥
#   MESSAGE_ENCRYPTION_KEY  敏感配置加密密钥（32 字节原文 / 64 位十六进制 / Base64）

createdb axboot
cargo run
```

首次启动会按实体元数据建表、补列、补索引，并在 `SEED_DATA_ON_START=true` 时写入菜单、按钮权限、内置任务、字典和初始管理员。

```text
API        http://127.0.0.1:6010/api
Swagger UI http://127.0.0.1:6010/swagger-ui
OpenAPI    http://127.0.0.1:6010/api-docs/platform.json
```

### 2. 前端

```bash
cd frontend
pnpm install
pnpm dev          # http://localhost:6011 ，/api 与 WebSocket 已代理到 127.0.0.1:6010
```

### 3. 登录

初始管理员：`admin` / `admin123`（密码以 Argon2id 存储，首次登录后请立即修改）。

### 4. 调一个接口

```bash
curl -X POST http://127.0.0.1:6010/api/platform/login \
  -H 'Content-Type: application/json' \
  -d '{"account":"admin","password":"admin123"}'

# 之后携带
# Authorization: Bearer <token>
# X-Language: zh-CN
```

统一响应信封：

```json
{ "code": 0, "msg": "ok", "data": {} }
```

错误响应保留语义化 HTTP 状态码（400 / 401 / 403 / 404 / 423 / 500），`msg` 为可直接展示的提示，`data` 为 `null`；`500` 只返回通用文案，细节进错误日志。

---

## 核心机制

### 启动即装配

Boot 感体现在启动链路：`cargo run` 之后没有第二步。

```text
.env / 环境变量
  → 日志（DB_LOG_SQL 决定是否打印 SQL，优先于 RUST_LOG）
  → validate_routes()：路径规范、权限码格式、重复路由
  → Config::load()：服务、数据库、缓存、JWT、加密密钥
  → 雪花 ID → 连接池 + 缓存后端（Redis 连不上就降级直读库）
  → auto_schema：按实体元数据建表 / 补列 / 补索引 / 维护分区
  → 种子数据（SEED_DATA_ON_START）：管理员、菜单、按钮权限、设置、字典、内置任务
  → scheduler：装载启用中的 cron 任务
  → 路由装配 + 中间件（CORS、i18n、操作日志、panic 捕获）
  → 监听 :6010
```

第一次启动（`SYNC_PLATFORM_SCHEMA_ON_START=true`，样例默认开启）就把库准备好；之后的每次启动只做增量补齐，重复执行结果不变。

### 路由即注册

```rust
#[axboot_api_macro::api_route(get, path = "/platform/orders", permission = "order:read", summary = "订单列表")]
pub async fn list(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<OrderResponse>>> {
    Ok(ApiResponse::ok(service::list(&state, query).await?))
}
```

一个属性宏同时做三件事：注册到 Axum、写进 OpenAPI、绑定按钮权限码（`permission = "资源:动作"`，公开接口用 `access = "public" | "authenticated"`）。启动时 `validate_routes()` 校验路径合法性、权限码格式与重复路由，`cargo test` 还会检查路由与文档是否一致。

### 实体即表结构

```rust
use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;

pub mod order {
    use super::*;

    #[table_meta(
        table_comment = "订单表",
        label = "订单",
        scope = "platform",
        resource = "orders",
        keyword = ["order_no", "customer_name"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "orders", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "订单 ID", filter)]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,

        #[column_meta(comment = "订单号", audit, max_length = 32, filter)]
        pub order_no: String,

        #[column_meta(comment = "客户名称", audit, max_length = 100, filter)]
        pub customer_name: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
}
```

`#[table_meta]` 在编译期把实体登记到 `inventory`，启动时 `shared::auto_schema` 按元数据建表、补列、补索引、维护分区。同一份元数据还驱动：动态过滤白名单（`filter`）、表格导入导出列（`grid_*`）、操作日志字段与脱敏（`audit`）、接口文档字段说明。

### 数据范围

`DataAccess` 描述当前用户可见的部门集合，配合 `data_access_user_condition!` / `data_access_org_condition!` 把范围条件拼进查询。默认按部门隔离，需要别的隔离维度（站点、货主、租户）时在自己的 service 里扩展，不改内核。

### 审计与错误

写操作由中间件记录操作日志，带字段级前后值与敏感字段脱敏；高频接口用 `#[skip_operation_log]` 排除（5xx 仍进错误日志）。业务错误统一用 `AppError`（`Validation` / `NotFound` / `Forbidden` / `Internal` 等），`Internal` 只对外返回通用文案，详细信息带堆栈进错误日志。

---

## 新增业务模块

以"订单"为例，全程不写建表 SQL：

1. `src/platform/modules/business/order/models.rs`：用 `#[table_meta]` + `#[column_meta]` 标注实体，启动后自动建表。
2. `src/platform/modules/business/order/service.rs`：事务、校验、审计。
3. `src/platform/modules/business/order/api.rs`：每个处理函数加 `#[api_route(...)]`。
4. `src/migration/menu_features.rs` 的 `BUTTON_MENUS` 里补按钮权限码（`order:read` / `order:create` …）。
5. `src/migration/menus.rs` 的 `PLATFORM_MENU_SEEDS` 里补菜单，父目录指向已有 dir 或新建 dir。
6. `platform/modules/business/mod.rs` 与 `platform/modules/mod.rs` 里 `pub mod` 注册。
7. 可选：`shared/scheduler.rs` 的 `BUILTIN_JOBS` 加周期任务，并在 `dispatch` 补分支。
8. `cargo test --workspace`：路由/文档一致性、菜单 code 唯一性、按钮父菜单存在性等测试会覆盖新模块。

前端配套（5 步）：

1. `platform-web/src/api/modules/<domain>/` 加接口，并在同目录 `index.ts` 汇总导出。
2. `platform-web/src/views/<domain>/` 加页面，列表用 `DataTable`，弹窗用 `ResizableDialog`，下拉用 `Select` / `TreeSelect`。
3. `platform-web/src/app.ts` 的 `pageByPath` 注册"路径 → 组件"。
4. `shared/src/i18n/index.ts` 补中英文案（菜单标题按菜单 `code` 取名）。
5. 后端补菜单与权限码，保证与 `v-permission` 一致。

业务逻辑放 `platform-web/src`，`shared/` 只放跨模块复用件。

---

## 配置

完整字段见 [`backend/.env.example`](backend/.env.example)。生产环境至少要改这四项：`DATABASE_URL`、`PLATFORM_JWT_SECRET`、`CREDENTIAL_ENCRYPTION_KEY`（未设置时回退读 `MESSAGE_ENCRYPTION_KEY`）、数据库账号密码。

| 变量 | 默认值 | 说明 |
| --- | --- | --- |
| `SERVER_HOST` / `SERVER_PORT` | `127.0.0.1` / `6010` | 监听地址，容器内改 `0.0.0.0` |
| `DATABASE_URL` | 本地示例串 | PostgreSQL 连接串 |
| `PLATFORM_JWT_SECRET` | `change-me-in-production` | JWT 签名密钥，必须替换 |
| `JWT_EXPIRE_SECONDS` | `13600` | 访问令牌有效期（秒） |
| `MAX_LOGIN_FAILED` / `LOCK_MINUTES` | `3` / `5` | 连续失败锁定阈值与锁定时长 |
| `SYNC_PLATFORM_SCHEMA_ON_START` | `true` | 启动时按实体元数据同步表结构 |
| `SEED_DATA_ON_START` | `true` | 启动时写入菜单、管理员、字典等种子数据 |
| `CACHE_BACKEND` | `memory` | `memory` / `redis` / `disabled` |
| `REDIS_URL` | `redis://127.0.0.1:6379/0` | `CACHE_BACKEND=redis` 时生效 |
| `MESSAGE_ENCRYPTION_KEY` | 空 | 推送通道凭据与敏感设置的加密密钥，一经设定不要更改 |
| `I18N_ENABLED` / `I18N_DEFAULT_LANGUAGE` | `true` / `zh-CN` | 是否按请求语言翻译响应 |
| `ID_WORKER_ID` | `0` | 雪花 ID 工作节点，多实例部署必须各不相同 |
| `DB_LOG_SQL` | `false` | 是否打印每条 SQL（优先于 `RUST_LOG`） |

---

## 构建与测试

```bash
# 后端
cd backend
cargo check --workspace
cargo test --workspace        # 247 项，其中 5 项需真实 PostgreSQL，默认 #[ignore]
                              # 需要时设置 TEST_DATABASE_URL 后加 -- --ignored 执行

# 前端
cd frontend
pnpm typecheck                # vue-tsc，0 error
pnpm build                    # 产物 platform-web/dist，base=/admin/
```

`entity-meta` 与 `api-macro` 是 workspace 成员，检查与测试请用 `--workspace`。

---

## 部署

### 一键打包（推荐）

仓库根目录提供 Windows 与 Linux 两份等价脚本，产物统一落在 `out/`：

| 命令 | 产物 |
| --- | --- |
| `publish.bat` / `./publish.sh` | Linux x64 musl 静态二进制 + 前端 dist + 部署文件，打成 `tar.gz`（需要 Docker） |
| `publish.bat native` / `./publish.sh native` | 当前平台 `cargo build --release` + 前端 dist + `tar.gz`（不需要 Docker） |
| `publish.bat docker` / `./publish.sh docker` | `axboot-api` / `axboot-web` 镜像 tar + `docker-compose.yml` + `api.env` |

发布包结构：`api/axboot`、`api/.env.example`、`api/start.sh`、`api/axboot.service`、`web/`（前端 dist）。

### 单文件二进制

```bash
cd backend
cargo build --release         # target/release/axboot
```

### Docker

```bash
cd backend
docker build --target runtime -t axboot-api:latest .

cd ../frontend
docker build -f platform-web/Dockerfile -t axboot-web:latest .

cd .. && docker compose up -d   # 根目录 docker-compose.yml：API 3000、管理端 8080
```

后端镜像用 musl 静态构建，产物可跑在任意 glibc / musl Linux；前端镜像由 nginx 托管，约定挂在 `/admin/` 并把 `/api` 反代到后端。

### systemd

```bash
cp deploy/axboot.service /etc/systemd/system/
systemctl enable --now axboot
```

### 多实例注意事项

- `ID_WORKER_ID` 必须每台不同。
- 缓存切 `CACHE_BACKEND=redis`，否则各实例内存缓存不一致。
- `SYNC_PLATFORM_SCHEMA_ON_START` 只在发布窗口打开一台，避免并发 DDL。
- 定时任务在进程内运行，没有分布式锁，多副本会各自触发（见「框架边界」）。
- 前后端都上 HTTPS，数据库与管理端口不要暴露公网。

---

## 框架边界

- **不含任何业务代码**：没有业务实体、业务菜单、业务任务、业务 SQL，仓库里只有可复用的底座。
- **单库单 schema**：默认全部表落在 `public`。多租户（独立 Schema 或 `tenant_id` 列隔离）需要在外层扩展。
- **定时任务无分布式锁**：调度器跑在 API 进程内，多副本部署前请自行加分布式防重。
- **消息收件主体只有平台用户**：接自有账号体系时扩展 `shared/message/service.rs::resolve_targets` 与 `list_recipient_options`。
- **Swagger UI 资源走 CDN**：离线环境需自托管 `swagger-ui` 静态资源。
- **首次启动需要建表权限**：生产环境请先备份，并确认 `SYNC_PLATFORM_SCHEMA_ON_START` 的开关策略。

---

## 文档

- [后端详细说明](backend/README.md)：能力清单、核心机制、模块扩展示例、部署细节。
- [前端详细说明](frontend/README.md)：应用壳结构、页面清单、与后端的接口契约、新增页面流程。
- 运行后的 Swagger UI 与 `api-docs/platform.json` 是接口的最终事实来源。

---

## 在线体验与交流
** 演示站点 **：<https://axboot.pqcloud.top/>
** 案例站点 **：<https://cp.pqcloud.top/case/>

一个用 AxBoot 搭起来的线上站点，可以直接看真实跑起来的样子（站点内容与本框架无关，仅作运行效果参考）。

**微信**：`xongzi`，欢迎交流选型、扩展和二次开发；也建议把问题提到仓库 issue 里，后来的人能搜到。

---

## 贡献

欢迎 issue 与 PR。提 issue 请附上版本、复现步骤和相关日志（注意先脱敏）；提 PR 前建议本地跑通：

```bash
cd backend && cargo fmt --all && cargo clippy --workspace && cargo test --workspace
cd frontend && pnpm typecheck && pnpm build
```

新增能力请沿用现有约定：路由用 `#[api_route]`、表结构用 `#[table_meta]`、错误用 `AppError`、列表用 `DataTable`，不要在框架层塞业务逻辑。

想直接聊也可以加微信 `xongzi`，注明来意即可。

---

## 许可证

[MIT](LICENSE)

---

## English

**AxBoot is a full-stack admin framework built on Rust (Axum + SeaORM) and Vue 3 (Vite + Element Plus, with Vben Admin 5 as the layout/theme core).** It ships the parts every back office rewrites — authentication, RBAC, department data scopes, audit logs, cron jobs, dictionaries, i18n, file storage, messaging, grid import/export — and leaves the business to you.

The framework is metadata-driven. A single `#[api_route]` attribute registers the Axum route, emits the OpenAPI operation, and binds the button permission code. A single `#[table_meta]` attribute drives DDL generation, the dynamic-filter whitelist, import/export columns, and API field descriptions. Adding a module requires no handwritten `CREATE TABLE`.

### Why "AxBoot"

`Ax` is the stack: Axum, Tower, SeaORM, utoipa, tokio-cron-scheduler. `Boot` is the promise: like Spring Boot, assembly is the framework's job, not yours.

| Spring Boot | AxBoot |
| --- | --- |
| `spring-boot-starter-web` | Axum 0.8 + Tower layers; routes registered by `#[api_route]` |
| Auto-configuration | Startup assembles from `inventory`-registered entity and route metadata: DDL, routes, OpenAPI |
| `application.yml` + `@ConfigurationProperties` | `.env` + settings table (JSON per category, secrets AES-GCM encrypted) |
| Spring Security method rules | Route-level permission middleware + button permission codes |
| Flyway / Liquibase | `#[table_meta]` + `auto_schema`: create/patch tables, indexes and partitions, plus idempotent seeds |
| Actuator endpoints | Login / operation / error audit logs and a cache self-check page in the admin UI |
| A pile of starters | Built-in modules under `platform/modules/base`, opted in with `pub mod` |

`cargo run` is the whole setup: config → route validation → ID, database and cache → schema sync → seeds → scheduler → router, with no XML and no migration script to run first. And unlike a downloaded admin template, AxBoot is a runtime framework rather than a code generator: add the dependency, opt modules in with `pub mod`, and they join the assembly — upgrading never means regenerating your code.

### Highlights

- **Auth & identity** — JWT sessions, Argon2id password hashing, login-failure lockout, password change/reset.
- **RBAC & organization** — users, arbitrary-depth department tree, roles, menu tree, button permission codes, route-level enforcement.
- **Audit** — login logs, operation logs with field-level before/after values and masking, error logs with stack traces.
- **Scheduler** — in-process cron (`tokio-cron-scheduler` + `croner`), execution history, built-in job registry.
- **Settings & dictionaries** — JSON config per category with AES-GCM encryption for secrets; dictionary types/items with TypeScript export.
- **i18n** — DB-backed message translations, request language negotiation, optional AI-compatible batch translation.
- **Files** — local disk or S3-compatible object storage, multipart upload, soft delete and recycle.
- **Messaging** — in-app inbox with WebSocket push, WeCom/DingTalk bots, SMS, mini-program subscription messages, templates, retries, delivery records.
- **Grid I/O** — CSV/XLSX export, import templates and batched validation generated from entity metadata.
- **Cache & IDs** — memory/Redis/disabled backends with graceful degradation; snowflake IDs serialized as strings to avoid JS precision loss.
- **Frontend** — Vben 5 shell, permission directive, unified `DataTable` (server paging, nested AND/OR filters, persisted column settings, import/export), Chinese/English switching.

### Stack

Rust 2021 · Axum 0.8 · Tokio · SeaORM 2 · sqlx 0.9 · PostgreSQL 14+ · utoipa 5 · Vue 3.5 · TypeScript · Vite 8 · Pinia · Element Plus · Tailwind CSS · Docker · systemd

### Quick start

```bash
# backend
cd backend
cp .env.example .env         # set DATABASE_URL, PLATFORM_JWT_SECRET, MESSAGE_ENCRYPTION_KEY
createdb axboot
cargo run                    # http://127.0.0.1:6010 , Swagger UI at /swagger-ui

# frontend
cd frontend
pnpm install
pnpm dev                     # http://localhost:6011
```

Default administrator: `admin` / `admin123` — change it on first login.

Every response uses the same envelope; business errors keep meaningful HTTP status codes and a client-safe `msg`, while details go to the error log:

```json
{ "code": 0, "msg": "ok", "data": {} }
```

### Project layout

```text
backend/     Cargo workspace: api-macro, entity-meta, src/{platform,shared,migration}
frontend/    pnpm workspace: platform-web (app), shared (components + Vben 5 core)
```

### Testing & deployment

```bash
cd backend && cargo test --workspace   # 247 tests, 5 require a real PostgreSQL (ignored by default)
cd frontend && pnpm typecheck && pnpm build
```

```bash
cargo build --release                        # single static binary
docker build --target runtime -t axboot-api:latest .
docker build -f frontend/platform-web/Dockerfile -t axboot-web:latest frontend
cp deploy/axboot.service /etc/systemd/system/
```

One-shot packaging is wrapped in `publish.bat` (Windows) and `publish.sh` (Linux/macOS): the default mode builds the Linux x64 musl binary plus frontend `dist` into `out/axboot-release-<timestamp>.tar.gz`, `native` builds for the current platform without Docker, and `docker` exports both images with `docker-compose.yml` and `api.env`.

For multiple replicas: unique `ID_WORKER_ID` per instance, `CACHE_BACKEND=redis`, and open `SYNC_PLATFORM_SCHEMA_ON_START` on one instance only during a release window.

### Scope and limitations

- No business code at all: entities, menus, jobs and SQL are all yours to add.
- Single database, single `public` schema by default; multi-tenancy (separate schema or `tenant_id` column) is an outer-layer extension.
- The scheduler runs in-process without a distributed lock, so multiple replicas each fire jobs.
- Message recipients are platform users only; extend `shared/message/service.rs` to plug in another identity system.
- Swagger UI assets load from a CDN; host them yourself for offline deployments.

### Live demo & contact

- **Demo site built with AxBoot**: <https://axboot.pqcloud.top/> — a real deployment to look at; its content is unrelated to this framework.
- **WeChat**: `xongzi` — questions about adoption, extensions or secondary development are welcome, though issues in this repo are easier for others to find later.

### License

[MIT](LICENSE)
