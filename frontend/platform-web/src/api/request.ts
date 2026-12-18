import { createRequest, toTypedRequest } from '@shared/api/request'
import { configureGridIo } from '@shared/utils/grid-io'
import { clearAuth } from '../store/auth'

// 复用 shared 的统一 HTTP 客户端：解包 { code, msg, data }，401/403 分流集中维护
const service = createRequest({
  baseURL: '/api/platform',
  tokenKey: 'platform_token',
  onUnauthorized: () => {
    // 只清登录态，跳登录页由 shared 的拦截器按 hash/history 模式统一处理
    clearAuth()
  }
})

/** 带类型的请求门面：拦截器已解包响应体，泛型即业务数据类型 */
export const request = toTypedRequest(service)

// 表格导入导出复用同一个客户端：DataTable 只声明 io-base，不各自拼请求
configureGridIo(request)

export default request
