import request from '../../request'
import type { LoginResult, User, UserPayload } from '../../../types/api'

// 认证与平台用户管理
export const login = (data: { account: string; password: string }) =>
  request.post<LoginResult>('/login', data)
export const getMe = () => request.get<User>('/me')
export interface OwnProfilePayload {
  avatar?: string | null
  email?: string | null
  name?: string | null
  phone?: string | null
}
export const updateOwnProfile = (data: OwnProfilePayload) => request.put<User>('/me', data)
export const changeOwnPassword = (data: { old_password: string; new_password: string }) =>
  request.put<void>('/me/password', data)
export const getUsers = (params?: any) =>
  request.get<{ items: User[]; total: number }>('/users', { params })
export const createUser = (data: UserPayload) => request.post<User>('/users', data)
export const updateUser = (id: string, data: UserPayload) => request.put<User>(`/users/${id}`, data)
export const deleteUser = (id: string) => request.delete<void>(`/users/${id}`)
export const resetUserPassword = (id: string, password: string) =>
  request.put<void>(`/users/${id}/password`, { password })
export const unlockUser = (id: string) => request.put<void>(`/users/${id}/unlock`)
