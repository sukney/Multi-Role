/** 平台端接口数据模型 */

export interface LoginResult {
  token: string
  [key: string]: any
}

export type DataScope = 'all' | 'org' | 'org_and_children' | 'custom' | 'self'

export interface Org {
  id: string
  parent_id?: string | null
  nature?: string | null
  name: string
  code: string
  sort: number
  remark: string
  enabled: boolean
  created_at?: string
  children?: Org[]
  [key: string]: any
}

export interface OrgPayload {
  name: string
  code: string
  nature?: string | null
  parent_id?: string | null
  sort?: number
  remark?: string
  enabled?: boolean
}

export interface User {
  id: string
  username: string
  email?: string | null
  phone?: string | null
  name?: string | null
  avatar?: string | null
  org_id?: string | null
  org_name?: string | null
  enabled: boolean
  failed_attempts?: number
  locked_until?: string | null
  locked?: boolean
  role_ids?: string[]
  role_names?: string[]
  created_at?: string
  [key: string]: any
}

export interface Role {
  id: string
  name: string
  code: string
  description?: string | null
  data_scope: DataScope
  org_ids: string[]
  enabled: boolean
  [key: string]: any
}

export interface MenuNode {
  id: string
  parent_id?: string | null
  name: string
  code: string
  scope?: string
  menu_type?: string
  perm_code?: string
  path?: string | null
  icon?: string | null
  sort?: number
  children?: MenuNode[]
  [key: string]: any
}

export interface UserPayload {
  username: string
  email?: string | null
  phone?: string | null
  miniapp_openid?: string | null
  name?: string | null
  work_number?: string | null
  password?: string | null
  role_ids?: string[]
  org_id?: string | null
  enabled?: boolean
}

export interface RolePayload {
  name: string
  code: string
  description?: string
  data_scope?: DataScope
  org_ids?: string[]
  enabled?: boolean
}

export interface MenuPayload {
  scope: 'platform'
  parent_id?: string | null
  name: string
  code: string
  path?: string
  icon?: string
  sort?: number
  menu_type?: string
  perm_code?: string
}

export interface PermissionRouteView {
  method: string
  path: string
  handler: string
  summary?: string | null
}

export interface PermissionMenuBinding {
  id: string
  name: string
  parent_id?: string | null
  parent_name?: string | null
}

export interface PermissionCatalogItem {
  code: string
  scope: 'platform'
  resource: string
  action: string
  source: 'route' | 'frontend' | 'both'
  routes: PermissionRouteView[]
  menu_bindings: PermissionMenuBinding[]
  status: 'bound' | 'unbound'
}

export interface ScheduledTask {
  id: string
  code: string
  name: string
  description: string
  cron: string
  enabled: boolean
  last_run_at?: string | null
  last_status?: string | null
  next_run?: string | null
  created_at?: string
  updated_at?: string
  [key: string]: any
}

export interface ScheduledTaskLog {
  id: string
  task_code: string
  status: string
  started_at: string
  finished_at?: string | null
  duration_ms: number
  message: string
  [key: string]: any
}

/** 平台日志（登录 / 操作 / 系统错误） */
export interface LoginLog {
  id: string
  account: string
  status: string
  message: string
  ip: string
  user_agent: string
  browser: string
  os: string
  duration_ms: number
  created_at: string
  [key: string]: any
}

export interface OperationLog {
  id: string
  account: string
  method: string
  path: string
  query: string
  request_body: string
  response_status: number
  response_body: string
  duration_ms: number
  ip: string
  user_agent: string
  browser: string
  os: string
  created_at: string
  description: string
  summary: string
  [key: string]: any
}

export interface ErrorLog {
  id: string
  level: string
  method: string
  path: string
  status: number
  message: string
  detail: string
  ip: string
  created_at: string
  [key: string]: any
}

/** 后端响应翻译管理 */
export type TranslationStatus = 'pending' | 'translated' | 'failed'

export interface Translation {
  id: string
  source_text: string
  source_language: string
  target_language: string
  translated_text?: string | null
  status: TranslationStatus
  provider?: string | null
  last_error: string
  enabled: boolean
  created_at: string
  updated_at: string
  _switching?: boolean
}

export interface TranslationPayload {
  source_text: string
  translated_text?: string | null
  enabled?: boolean
  target_language?: string
}

export interface TranslationUpdatePayload {
  translated_text?: string | null
  enabled?: boolean
}

export interface TranslationOverview {
  total: number
  pending: number
  translated: number
  failed: number
  enabled: number
  cached: number
  auto_translate: boolean
  provider_ready: boolean
  base_url: string
  model: string
  timeout_seconds: number
}
