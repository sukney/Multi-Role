import request from '../../request'
import type { SettingView } from '@shared/types/settings'

export const getSystemSettings = () => request.get<SettingView[]>('/settings')
export const saveSystemSetting = (category: string, config: Record<string, unknown>) =>
  request.put(`/settings/${category}`, { config })