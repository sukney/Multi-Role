// v-permission 指令：挂载时若无对应按钮权限码则从 DOM 移除该元素
import type { Directive, DirectiveBinding } from 'vue'
import { hasPerm } from '../utils/access'

export const permission: Directive<HTMLElement, string | string[]> = {
  mounted(el: HTMLElement, binding: DirectiveBinding<string | string[]>) {
    if (!hasPerm(binding.value)) {
      el.parentNode?.removeChild(el)
    }
  },
}

export default permission
