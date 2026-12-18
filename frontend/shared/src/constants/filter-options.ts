/**
 * 列表过滤器枚举选项（label 中文 / value 后端码值）。
 *
 * 用途：列上写 `filterOptions: FILTER_OPTIONS.xxx` 后，动态过滤器会把该列判为
 * `select` 类（见 utils/dynamic-filter.ts 的 filterKind），下拉直选、默认操作符
 * 变成「等于」，避免用户手打英文码导致「选了没效果」。
 *
 * 新增业务枚举时，在业务模块里补键值，不要往这里塞业务码值。
 */
export interface FilterOption {
  label: string
  value: string
}

const opt = (label: string, value: string): FilterOption => ({ label, value })

export const FILTER_OPTIONS: Record<string, FilterOption[]> = {
  /** 通用启用状态 */
  enabledStatus: [opt('启用', 'ENABLED'), opt('冻结', 'FROZEN')],

  /** 登录日志结果 */
  loginStatus: [opt('成功', 'success'), opt('失败', 'failed')],
  /** 定时任务执行结果 */
  taskStatus: [opt('成功', 'success'), opt('失败', 'failed')],

  /** HTTP 方法 */
  httpMethod: [
    opt('GET', 'GET'),
    opt('POST', 'POST'),
    opt('PUT', 'PUT'),
    opt('PATCH', 'PATCH'),
    opt('DELETE', 'DELETE')
  ],

  /** 菜单类型 */
  menuType: [opt('目录', 'dir'), opt('菜单', 'menu'), opt('按钮', 'button')],

  /** 消息分类 */
  msgCategory: [opt('公告', 'announcement'), opt('系统', 'system'), opt('待办', 'todo')],
  /** 消息级别 */
  msgLevel: [opt('提示', 'info'), opt('警告', 'warning'), opt('严重', 'critical')],
  /** 消息状态 */
  msgStatus: [opt('已发布', 'published'), opt('已撤回', 'revoked')]
}