import request from '../../request'
import type {
  MenuNode,
  MenuPayload,
  PermissionCatalogItem,
  Role,
  RolePayload,
  User
} from '../../../types/api'

// 角色与菜单管理
export const getRoles = (params?: any) =>
  request.get<{ items: Role[]; total: number }>('/roles', { params })
export const createRole = (data: RolePayload) => request.post<Role>('/roles', data)
export const updateRole = (id: string, data: RolePayload) => request.put<Role>(`/roles/${id}`, data)
export const deleteRole = (id: string) => request.delete<void>(`/roles/${id}`)
export const getMenus = (params?: any) =>
  request.get<MenuNode[]>('/menus', { params: { ...params, scope: 'platform' } })
export const createMenu = (data: MenuPayload) => request.post<MenuNode>('/menus', data)
export const updateMenu = (id: string, data: MenuPayload) =>
  request.put<MenuNode>(`/menus/${id}`, data)
export const deleteMenu = (id: string) => request.delete<void>(`/menus/${id}`)
export const getPermissionCatalog = () =>
  request.get<PermissionCatalogItem[]>('/permission-catalog', { params: { scope: 'platform' } })
export const getRoleMenus = (id: string) => request.get<string[]>(`/roles/${id}/menus`)
export const setRoleMenus = (id: string, ids: string[]) =>
  request.put<void>(`/roles/${id}/menus`, { ids })
export const getMyAccess = () =>
  request.get<{ user: User; menus: MenuNode[]; permissions: string[] }>('/my-access')
