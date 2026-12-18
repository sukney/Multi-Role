// 按钮级权限访问态：模块级响应式保存当前用户可见的权限码（operations）
// 由 admin 登录态适配层与业务登录页写入；v-permission 指令与业务代码通过 hasPerm 判断显隐。
import { ref } from 'vue'

const operations = ref<string[]>([])

/** 覆盖当前权限码集合（内存响应式）。持久化到 localStorage 由调用方负责。 */
export function setOperations(list: string[]): void {
  operations.value = Array.isArray(list) ? [...list] : []
}

/** 当前权限码集合（只读快照） */
export function getOperationList(): string[] {
  return operations.value
}

/**
 * 是否拥有指定权限码。
 * - 未传 code 或空数组：放行
 * - 含超级码 `*` 或 `*:*:*`：放行
 * - operations 尚未加载（空集合）：放行，避免加载态误隐藏
 * - 否则要求命中任一 code
 */
export function hasPerm(code?: string | string[]): boolean {
  if (!code || (Array.isArray(code) && code.length === 0)) return true
  const ops = operations.value
  if (ops.includes('*') || ops.includes('*:*:*')) return true
  if (ops.length === 0) return true
  const codes = Array.isArray(code) ? code : [code]
  return codes.some((c) => ops.includes(c))
}
