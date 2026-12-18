// 登录态本地存储（token + 当前用户信息）
import type { MenuNode, User } from '../types/api'

const TOKEN_KEY = 'platform_token'
const USER_KEY = 'platform_user'
const OPS_KEY = 'platform_ops'
const MENUS_KEY = 'platform_menus'
const MENU_CACHE_VERSION_KEY = 'platform_menu_cache_v'
const MENU_CACHE_VERSION = '10'

// 菜单或权限结构升级时废弃旧缓存，并由布局重新拉取；保留用户与 token。
function ensureMenuCacheVersion(): void {
  if (localStorage.getItem(MENU_CACHE_VERSION_KEY) === MENU_CACHE_VERSION) return
  localStorage.removeItem(MENUS_KEY)
  localStorage.removeItem(OPS_KEY)
  localStorage.setItem(MENU_CACHE_VERSION_KEY, MENU_CACHE_VERSION)
}

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY)
}

export function setToken(token: string): void {
  localStorage.setItem(TOKEN_KEY, token)
  // 通知消息中心 WS 客户端以新票据重连（登录/换 token 场景）。
  window.dispatchEvent(new CustomEvent('platform-auth-token-changed'))
}

export function getUser(): User | null {
  try {
    return JSON.parse(localStorage.getItem(USER_KEY) || 'null') as User | null
  } catch {
    return null
  }
}

export function setUser(user: User | null): void {
  ensureMenuCacheVersion()
  localStorage.setItem(USER_KEY, JSON.stringify(user))
}

// 按钮权限码集合（operations）持久化
export function setOperations(list: string[]): void {
  localStorage.setItem(OPS_KEY, JSON.stringify(list))
}

export function getOperations(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(OPS_KEY) || '[]')
    return Array.isArray(v) ? (v as string[]) : []
  } catch {
    return []
  }
}

// 导航菜单持久化（登录后一次性拉取，主界面直接读缓存即时渲染）
export function setMenus(list: MenuNode[]): void {
  ensureMenuCacheVersion()
  localStorage.setItem(MENUS_KEY, JSON.stringify(list))
}

export function getMenus(): MenuNode[] {
  ensureMenuCacheVersion()
  try {
    const v = JSON.parse(localStorage.getItem(MENUS_KEY) || '[]')
    return Array.isArray(v) ? (v as MenuNode[]) : []
  } catch {
    return []
  }
}

export function clearAuth(): void {
  localStorage.removeItem(TOKEN_KEY)
  localStorage.removeItem(USER_KEY)
  localStorage.removeItem(OPS_KEY)
  localStorage.removeItem(MENUS_KEY)
  localStorage.removeItem(MENU_CACHE_VERSION_KEY)
}
