import request from '../../request'
import type { Org, OrgPayload } from '../../../types/api'

// 部门管理（完整树，服务端不分页）
export const getOrgs = (params?: any) =>
  request.get<Org[]>('/orgs', { params })
export const getAssignableOrgs = () =>
  request.get<Org[]>('/orgs/assignable')
export const createOrg = (data: OrgPayload) =>
  request.post<Org>('/orgs', data)
export const updateOrg = (id: string, data: OrgPayload) =>
  request.put<Org>(`/orgs/${id}`, data)
export const deleteOrg = (id: string) => request.delete<void>(`/orgs/${id}`)
