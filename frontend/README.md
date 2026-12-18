# AxBoot 前端框架

AxBoot 框架的管理后台前端。基于 **Vue 3 + Vite 8 + TypeScript + Element Plus**，内核取自 Vben Admin 5 的核心库（布局、主题、菜单、偏好设置、i18n），外层是 AxBoot 自己的中后台应用壳：登录、动态菜单路由、权限指令、表格、导入导出、文件上传、消息中心、系统设置。

本目录是**纯框架**，不含任何业务模块（无堆场、过磅、停车、车辆、企业端等）。业务页面按「新增业务模块」的约定往上叠。

---

## 目录结构

```
frontend/
├── platform-web/                 # 管理端应用（唯一可运行的应用）
│   ├── index.html
│   ├── vite.config.ts            # 端口 6011，生产 base=/admin/
│   ├── tsconfig.json             # @shared/* 与 @vben/* 路径别名
│   ├── Dockerfile                # 构建 + nginx 托管
│   ├── deploy/nginx.conf          # /admin/ 挂载、/api 反代
│   └── src/
│       ├── main.ts               # 应用入口：装配 Element Plus、i18n、权限指令
│       ├── app.ts                # 应用装配：登录态、API 绑定、页面目录、菜单路径映射
│       ├── api/                  # HTTP 客户端与接口模块
│       │   ├── request.ts        # axios 实例（token 注入、401 跳登录、错误提示）
│       │   ├── message-ws.ts     # 站内消息 WebSocket
│       │   └── modules/base/     # 框架自带接口：identity/authorization/organization/
│       │                         #   menu/settings/dictionary/translation/scheduler/
│       │                         #   cache/file/audit/message
│       ├── store/auth.ts         # 登录态（用户、token、权限码、菜单）
│       ├── components/           # MessageBell 等应用级组件
│       ├── types/api.ts          # 后端契约类型
│       ├── styles/global.css
│       └── views/base/           # 框架自带页面（见下表）
└── shared/                       # 共享层（pnpm workspace 包 @axboot/frontend-shared）
    └── src/
        ├── api/request.ts        # HTTP 客户端工厂（token/错误/loading 可配置）
        ├── app/                  # 应用壳：application.ts / bootstrap.ts / router / layouts
        │                         #   /adapter（Element Plus 组件适配）/locales/guard
        ├── components/           # DataTable、Select、SelectTable、TreeSelect、FileManager,
        │                         #   FileUpload、ImageUpload、ResizableDialog、SettingsPanel、
        │                         #   SettingsForm、MessagePushSettings、StorageSettings、
        │                         #   LoginLayout、DictionaryPanel、FilterGroupEditor、FilterRow
        ├── constants/            # filter-options（下拉枚举）、其它常量
        ├── directives/permission.ts
        ├── i18n/index.ts         # 中英双语字典（菜单 code 与页面文案的唯一来源）
        ├── settings.ts           # 系统设置的分类与字段定义（与后端 setting definitions 对齐）
        ├── styles/               # 全局样式与主题变量
        ├── types/                # 表格、设置、存储等类型
        ├── utils/                # dynamic-filter、format、grid-io、table-io、
        │                         #   table-settings、upload、access、log-date-filter
        └── packages/             # Vben 5 核心库（@core/*、effects/*、icons、locales …）
            └── internal/         # vite-config、tailwind-config、tsconfig、app-shell
```

`shared` 既是可被 `@shared/*` 直接引用的源码目录，也是 workspace 包 `@axboot/frontend-shared`（`package.json` 里用 `link:./shared` 挂到根工程）。

---

## 快速开始

要求 Node ≥ 20.19 或 ≥ 22.12，pnpm 12。

```bash
cd frontend
pnpm install

pnpm dev        # 开发：http://localhost:6011
pnpm build      # 生产构建：platform-web/dist（base=/admin/）
pnpm preview    # 本地预览构建产物
pnpm typecheck  # vue-tsc 类型检查（见文末「已知事项」）
```

后端默认跑在 `6010`，前端通过 `/api` 前缀访问，开发期由 `VITE_GLOB_API_URL=/api` 决定；跨端口调试时在 `platform-web/vite.config.ts` 或 `shared/src/internal/app-shell/vite-config.ts` 里配置代理即可。

环境变量（根目录 `.env*`）：

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `VITE_APP_TITLE` | `AxBoot` | 浏览器标题 |
| `VITE_APP_NAMESPACE` | `axboot` | 存储命名空间、样式前缀 |
| `VITE_APP_STORE_SECURE_KEY` | `axboot-local-storage` | 本地加密存储密钥 |
| `VITE_GLOB_API_URL` | `/api` | 接口前缀 |
| `VITE_ROUTER_HISTORY` | `hash` | 路由模式，hash 免服务端 rewrite |
| `VITE_PORT` | `5173` | 仅当不使用 vite.config 的 port 时生效 |

---

## 和后端怎么接

1. **菜单驱动路由**：登录后调 `/api/menus/routes`（或等价接口）拿菜单树，前端按 `path` 找页面组件。映射表在 `platform-web/src/app.ts` 的 `pageByPath`，找不到就落到兜底 404 页。新增页面 = 加一条映射 + 后端种一条菜单。
2. **权限码**：`v-permission="'user:manage'"` 指令 + `store/auth.ts` 里的权限集合，超管码 `*` 直接放行。按钮权限码由后端 `menu_features` 表下发。
3. **系统设置**：`shared/src/settings.ts` 声明分类与字段，`SettingsPanel.vue` 负责渲染与保存，后端 `/api/platform/settings` 提供定义与值。新增一类设置 = 在 settings.ts 加分类 + 后端加 definition。
4. **表格**：`DataTable.vue` 是统一的列表容器（列配置、筛选、排序、分页、列设置持久化、导入导出、行操作插槽）。
5. **i18n**：`shared/src/i18n/index.ts` 一份中英字典，菜单标题按菜单 `code` 取名（`menus.platform_users` 之类）。

框架自带页面（`platform-web/src/views/base/`）：

| 路径 | 页面 | 说明 |
| --- | --- | --- |
| `/dashboard` | Dashboard | 概览与快捷入口 |
| `/users` `/roles` `/menus` `/orgs` | 用户 / 角色 / 菜单 / 部门 | RBAC 基础 |
| `/messages` | MessageInbox | 站内消息收件箱 |
| `/message-announcements` | MessageAnnouncements | 发布公告（站内信 / 邮件 / 短信 / 小程序订阅） |
| `/message-templates` | MessageTemplates | 消息模板 |
| `/message-deliveries` | MessageDeliveries | 投递记录 |
| `/settings` | SystemSettings | 系统设置（支付 / 小程序 / 消息推送 / 对象存储） |
| `/dictionaries` | DictionaryList | 数据字典 |
| `/translations` | TranslationList | 文案翻译 |
| `/scheduled-tasks` | ScheduledTaskList | 定时任务（Cron） |
| `/cache-test` | CacheTest | 缓存读写自检 |
| `/files` | FileManager | 私有文件管理（分片上传） |
| `/login-logs` `/operation-logs` `/error-logs` | 审计日志 | 登录 / 操作 / 错误 |

---

## 新增一个业务模块（前端）

1. 在 `platform-web/src/api/modules/<domain>/` 加接口文件，并在 `api/modules/<domain>/index.ts` 汇总导出。
2. 在 `platform-web/src/views/<domain>/` 加页面；列表页用 `DataTable`，表单弹窗用 `ResizableDialog`，下拉选择用 `Select` / `TreeSelect`。
3. 在 `platform-web/src/app.ts` 的 `pageByPath` 注册路径 → 组件；`pages` 的 `import.meta.glob` 会自动收集。
4. 在 `shared/src/i18n/index.ts` 补中文与英文文案。
5. 后端种菜单（`src/migration/menus.rs`）与按钮权限（`menu_features.rs`），权限码与 `v-permission` 对齐。

不要在 `shared/` 里写业务逻辑：shared 只放跨模块复用件，业务放 `platform-web/src`。

---

## 部署

```bash
# 镜像（在 frontend 目录执行）
docker build -f platform-web/Dockerfile -t axboot-frontend:latest .
```

nginx 配置（`platform-web/deploy/nginx.conf`）约定：

- 前端挂在 `/admin/` 下，两种挂法都支持（透传 `/admin/` 或外层 `proxy_pass` 剥前缀）；
- `/api` 反代到后端；
- `index.html` 不缓存，带 hash 的静态资源长缓存。

后端（AxBoot / Rust）默认 `6010`，接口前缀 `/api`，菜单与权限码都以它为准。

---

## 框架边界与已知事项

- **只含管理端**：原来的企业端 / 车主端（H5、小程序侧）整体未纳入，需要时按上面的模块约定另建应用或页面。
- **业务已清空**：视图、接口、字典、设置项、i18n 文案里的堆场 / 过磅 / 停车 / 车辆 / 边缘主机等内容全部移除；`settings.ts` 只保留支付、小程序、消息推送、对象存储四类。
- **`pnpm typecheck` 已清零**：`vue-tsc` 0 error。原工程遗留的类型告警（模板 slot 参数隐式 `any`、`noUncheckedIndexedAccess` 下的下标访问、`upload.ts` 的 SHA-256 索引、`StorageSettings` 的字符串索引）都按 `strict` 配置补齐，未放宽 `tsconfig`。新增代码请保持同一标准。
- **未做端到端联调**：本仓库验证了 `pnpm install` + `pnpm typecheck` + `pnpm build`（产物 `platform-web/dist`）。登录、菜单下发、文件上传等链路需配合后端实跑确认。