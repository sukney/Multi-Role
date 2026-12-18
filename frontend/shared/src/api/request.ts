import axios, { type AxiosInstance, type AxiosRequestConfig } from 'axios'
import { ElMessage, ElMessageBox } from 'element-plus'
import { LOGIN_PATH } from '@vben/constants'
import { locale, t, translateServerMessage } from '../i18n'

/** 路由模式：生产是 hash（.env.production），开发默认 history，跳登录必须按模式分流。 */
const HASH_ROUTER = import.meta.env.VITE_ROUTER_HISTORY === 'hash'

/** 应用基座（平台端部署在 /admin 下），拼登录地址时统一带上。 */
function baseUrl(): string {
  const base = import.meta.env.BASE_URL || '/'
  return base.endsWith('/') ? base : `${base}/`
}

/** 是否在登录页：history 看 pathname，hash 看 hash；混用会让 401 只弹提示、不再跳转。 */
function onLoginPage(): boolean {
  return HASH_ROUTER
    ? window.location.hash.includes('/login')
    : window.location.pathname.includes('/login')
}

/** 兜底跳登录页（应用未提供 onUnauthorized 时用），按路由模式选真实路径或 hash。 */
function goLoginPage(): void {
  // baseUrl() 自带结尾斜杠、LOGIN_PATH 自带开头斜杠，history 模式直接拼会得到
  // `//auth/login`，浏览器当成协议相对地址（host=auth）→ DNS 解析失败。
  // hash 模式要保留结尾斜杠：`/admin/#/auth/login`，去掉会变成 `/admin#...` 少一层目录。
  if (HASH_ROUTER) {
    window.location.replace(`${baseUrl()}#${LOGIN_PATH}`)
  } else {
    window.location.replace(`${baseUrl().replace(/\/+$/, '')}${LOGIN_PATH}`)
  }
}

/** 统一响应信封：成功 { code:0, msg:'ok', data }；错误 { code:<HTTP状态>, msg:<中文提示>, data:null } */
interface ApiEnvelope {
  code: number
  msg?: string
  data?: unknown
}

// 同一应用内的多个并发请求共用这一个弹窗状态。
let authPromptVisible = false

export interface CreateRequestOptions {
  /** API 前缀：/api/platform */
  baseURL: string
  /** localStorage 中存放 JWT 的键名 */
  tokenKey: string
  /** 用户确认重新登录时清除完整登录态并跳转；缺省仅清除 token 并跳 /login */
  onUnauthorized?: () => void
}

/**
 * 创建统一 HTTP 客户端：附加 JWT，并按统一信封 { code, msg, data } 解包。
 *
 * 约定：后端错误仍保留语义 HTTP 状态码，故非 2xx 走错误拦截器（据此做 401 跳登录 /
 * 403 无权限分流）；2xx 走成功拦截器读取 code 并返回内层 data，业务调用点拿到的仍是解包后的数据。
 */
export function createRequest({
  baseURL,
  tokenKey,
  onUnauthorized
}: CreateRequestOptions): AxiosInstance {
  const service = axios.create({
    baseURL,
    timeout: 15000
  })

  // 请求拦截：附加 JWT 与语言头
  service.interceptors.request.use((config) => {
    const token = localStorage.getItem(tokenKey)
    if (token) config.headers.Authorization = `Bearer ${token}`
    config.headers['X-Language'] = locale.value
    return config
  })

  // 响应拦截：统一解包信封 + 按语义状态码分流
  service.interceptors.response.use(
    (res): any => {
      const body = res.data as unknown
      // 信封结构：判 code 决定是否成功，成功返回内层 data
      if (body && typeof body === 'object' && 'code' in (body as ApiEnvelope)) {
        const { code, msg, data } = body as ApiEnvelope
        if (code !== 0) {
          if (code === 401 || code === 403) {
            handleAuthError(code, msg, tokenKey, onUnauthorized)
          } else {
            ElMessage.error(translateServerMessage(msg || t('auth.requestFailed')))
          }
          return Promise.reject(new Error(translateServerMessage(msg || t('auth.requestFailed'))))
        }
        return data
      }
      // 兼容非信封响应（如纯文本健康检查）：原样返回
      return body
    },
    (error) => {
      const status = error.response?.status as number | undefined
      const msg = (error.response?.data as ApiEnvelope | undefined)?.msg
      if (status === 401 || status === 403) {
        // 登录页的 401 是凭证错误，直接显示一条消息；其余统一走单例确认框。
        if (status === 401 && onLoginPage()) {
          ElMessage.error(translateServerMessage(msg || t('auth.wrongCredentials')))
        } else {
          handleAuthError(status, msg, tokenKey, onUnauthorized)
        }
        return Promise.reject(error)
      }
      ElMessage.error(translateServerMessage(msg || error.message || t('auth.requestFailed')))
      return Promise.reject(error)
    }
  )

  return service
}

/**
 * 401/403 只弹一个确认框，不再由拦截器额外弹出 ElMessage，避免并发请求刷屏。
 * 取消时保持当前页面与登录态不变；确认时才清理登录态并跳转。
 */
function handleAuthError(
  status: number,
  serverMessage: string | undefined,
  tokenKey: string,
  onUnauthorized?: () => void
): void {
  if (onLoginPage()) {
    ElMessage.error(translateServerMessage(serverMessage || (status === 403 ? t('auth.noPermission') : t('auth.wrongCredentials'))))
    return
  }
  if (authPromptVisible) return
  authPromptVisible = true

  const expired = status === 401
  const description = expired ? t('auth.expiredDescription') : t('auth.deniedDescription')

  void ElMessageBox.confirm(description, expired ? t('auth.sessionExpired') : t('auth.permissionDenied'), {
    confirmButtonText: t('auth.relogin'),
    cancelButtonText: t('auth.stay'),
    type: 'warning',
    closeOnClickModal: false,
    closeOnPressEscape: false
  }).then(() => {
    // 应用侧的 onUnauthorized 只负责清理登录态；跳转统一在这里按路由模式处理，
    // 原先由各端写 location.hash = '#/login'，history 模式下不会触发任何跳转，页面会卡死。
    if (onUnauthorized) onUnauthorized()
    else localStorage.removeItem(tokenKey)
    goLoginPage()
  }).catch(() => {
    // 取消或关闭弹窗：不清理登录态，也不离开当前页面。
  }).finally(() => {
    authPromptVisible = false
  })
}

/** 带类型的请求门面：拦截器已解包，因此泛型同时用于响应体 */
export interface TypedRequest {
  get<T>(url: string, config?: AxiosRequestConfig): Promise<T>
  post<T>(url: string, data?: unknown, config?: AxiosRequestConfig): Promise<T>
  put<T>(url: string, data?: unknown, config?: AxiosRequestConfig): Promise<T>
  delete<T>(url: string, config?: AxiosRequestConfig): Promise<T>
}

export function toTypedRequest(service: AxiosInstance): TypedRequest {
  return service as unknown as TypedRequest
}
