<template>
  <el-dialog
    v-model="dialogVisible"
    :title="title"
    :width="currentWidth"
    :append-to-body="appendToBody"
    :destroy-on-close="destroyOnClose"
    :close-on-click-modal="closeOnClickModal"
    :close-on-press-escape="closeOnPressEscape"
    :show-close="false"
    :modal="!allowPenetrate"
    :modal-penetrable="allowPenetrate"
    class="resizable-dialog"
    :class="{ 'is-maximized': isMaximized, 'resizable-dialog-penetrate': allowPenetrate }"
    @opened="onOpened"
    @closed="onClosed"
  >
    <template #header>
      <div class="dialog-header" @mousedown="startDrag">
        <span class="dialog-title">{{ title }}</span>
        <div class="header-actions">
          <el-button :icon="isMaximized ? CopyDocument : FullScreen" link @click.stop="toggleMaximize">
            {{ isMaximized ? '还原' : '最大化' }}
          </el-button>
          <el-button :icon="Close" link @click.stop="handleClose" />
        </div>
      </div>
    </template>
    
    <div class="dialog-body" :style="bodyStyle">
      <slot />
    </div>
    
    <template v-if="$slots.footer" #footer>
      <slot name="footer" />
    </template>
    
    <!-- 调整大小手柄 -->
    <div v-if="resizable && !isMaximized" class="resize-handle resize-handle-se" @mousedown.stop="startResize('se', $event)" />
    <div v-if="resizable && !isMaximized" class="resize-handle resize-handle-sw" @mousedown.stop="startResize('sw', $event)" />
    <div v-if="resizable && !isMaximized" class="resize-handle resize-handle-ne" @mousedown.stop="startResize('ne', $event)" />
    <div v-if="resizable && !isMaximized" class="resize-handle resize-handle-nw" @mousedown.stop="startResize('nw', $event)" />
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, ref, watch, type CSSProperties } from 'vue'
import { Close, CopyDocument, FullScreen } from '@element-plus/icons-vue'

interface Props {
  modelValue?: boolean
  title?: string
  width?: string | number
  appendToBody?: boolean
  destroyOnClose?: boolean
  closeOnClickModal?: boolean
  closeOnPressEscape?: boolean
  allowPenetrate?: boolean
  resizable?: boolean
  minWidth?: number
  minHeight?: number
  maxWidth?: number
  maxHeight?: number
}

const props = withDefaults(defineProps<Props>(), {
  modelValue: false,
  title: '',
  width: '50%',
  appendToBody: false,
  destroyOnClose: true,
  closeOnClickModal: false,
  closeOnPressEscape: true,
  allowPenetrate: false,
  resizable: true,
  minWidth: 300,
  minHeight: 200,
  maxWidth: Math.round(window.innerWidth * 0.9),
  maxHeight: Math.round(window.innerHeight * 0.9)
})

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  opened: []
  closed: []
}>()

const dialogVisible = ref(props.modelValue)
const isMaximized = ref(false)
const dialogElement = ref<any>(null)
const currentWidth = ref(props.width)

// 拖拽相关
const isDragging = ref(false)
const dragOffset = ref({ x: 0, y: 0 })
const position = ref({ x: 0, y: 0 })

// 调整大小相关
const isResizing = ref(false)
const resizeDirection = ref('')
const resizeStart = ref({ x: 0, y: 0, width: 0, height: 0 })
const size = ref({ width: 0, height: 0 })

watch(() => props.modelValue, (val) => {
  dialogVisible.value = val
  if (val) {
    isMaximized.value = false
    position.value = { x: 0, y: 0 }
    currentWidth.value = props.width
  }
})

watch(dialogVisible, (val) => {
  emit('update:modelValue', val)
})

const handleClose = () => {
  dialogVisible.value = false
  emit('update:modelValue', false)
}

const bodyStyle = computed<CSSProperties>(() => {
  if (isMaximized.value) {
    return {
      flex: '1',
      overflowX: 'hidden',
      overflowY: 'auto',
      minHeight: '0'
    }
  }
  return {}
})

const onOpened = () => {
  // 获取 dialog 元素
  setTimeout(() => {
    dialogElement.value = document.querySelector('.resizable-dialog')
    if (dialogElement.value) {
      const rect = dialogElement.value.getBoundingClientRect()
      size.value = { width: rect.width, height: rect.height }
    }
  }, 0)
  emit('opened')
}

const onClosed = () => {
  emit('closed')
}

const toggleMaximize = () => {
  isMaximized.value = !isMaximized.value
  
  if (isMaximized.value) {
    // 最大化时，通过内联样式强制设置全屏尺寸
    if (dialogElement.value) {
      dialogElement.value.style.setProperty('--el-dialog-width', '100vw')
      dialogElement.value.style.width = '100vw'
      dialogElement.value.style.height = '100vh'
      dialogElement.value.style.maxWidth = '100vw'
      dialogElement.value.style.maxHeight = '100vh'
      dialogElement.value.style.left = '0'
      dialogElement.value.style.top = '0'
      dialogElement.value.style.right = '0'
      dialogElement.value.style.bottom = '0'
      dialogElement.value.style.margin = '0'
      dialogElement.value.style.transform = 'none'
      dialogElement.value.style.position = 'fixed'
      dialogElement.value.style.display = 'flex'
      dialogElement.value.style.flexDirection = 'column'
    }
  } else {
    // 还原时，移除所有内联样式并重置位置
    position.value = { x: 0, y: 0 }
    if (dialogElement.value) {
      dialogElement.value.style.removeProperty('--el-dialog-width')
      dialogElement.value.style.width = ''
      dialogElement.value.style.height = ''
      dialogElement.value.style.maxWidth = ''
      dialogElement.value.style.maxHeight = ''
      dialogElement.value.style.left = ''
      dialogElement.value.style.top = ''
      dialogElement.value.style.right = ''
      dialogElement.value.style.bottom = ''
      dialogElement.value.style.margin = ''
      dialogElement.value.style.transform = ''
      dialogElement.value.style.position = ''
      dialogElement.value.style.display = ''
      dialogElement.value.style.flexDirection = ''
    }
  }
}

// 拖拽功能
const startDrag = (e: any) => {
  if (isMaximized.value) return
  if (e.target.closest('.header-actions')) return
  
  isDragging.value = true
  
  // 使用 getBoundingClientRect 获取弹窗的实际视觉位置
  const rect = dialogElement.value.getBoundingClientRect()
  
  // 计算鼠标相对于弹窗左上角的偏移
  dragOffset.value = {
    x: e.clientX - rect.left,
    y: e.clientY - rect.top
  }
  
  // 关键：在开始拖拽时，将弹窗从 margin 居中转换为 left/top 定位
  // 这样可以避免跳动，并保持弹窗在当前位置
  dialogElement.value.style.left = `${rect.left}px`
  dialogElement.value.style.top = `${rect.top}px`
  dialogElement.value.style.margin = '0'
  dialogElement.value.style.transform = 'none'
  
  // 添加拖拽类，移除过渡效果
  dialogElement.value.classList.add('is-dragging')
  
  document.addEventListener('mousemove', onDrag)
  document.addEventListener('mouseup', stopDrag)
  e.preventDefault()
}

const onDrag = (e: any) => {
  if (!isDragging.value) return
  
  // 计算新位置
  const newX = e.clientX - dragOffset.value.x
  const newY = e.clientY - dragOffset.value.y
  
  // 限制在视口范围内，但允许拖到最左边（x=0）
  position.value = {
    x: Math.max(0, Math.min(window.innerWidth - size.value.width, newX)),
    y: Math.max(0, Math.min(window.innerHeight - size.value.height, newY))
  }
  
  if (dialogElement.value) {
    // 使用 left 和 top 定位
    dialogElement.value.style.left = `${position.value.x}px`
    dialogElement.value.style.top = `${position.value.y}px`
    // 清除 transform，避免冲突
    dialogElement.value.style.transform = 'none'
    // 清除 margin，避免影响定位
    dialogElement.value.style.margin = '0'
  }
}

const stopDrag = () => {
  isDragging.value = false
  if (dialogElement.value) {
    dialogElement.value.classList.remove('is-dragging')
  }
  document.removeEventListener('mousemove', onDrag)
  document.removeEventListener('mouseup', stopDrag)
}

// 调整大小功能
const startResize = (direction: string, e: any) => {
  if (isMaximized.value || !e) return
  
  isResizing.value = true
  resizeDirection.value = direction
  resizeStart.value = {
    x: e.clientX,
    y: e.clientY,
    width: size.value.width,
    height: size.value.height
  }
  
  document.addEventListener('mousemove', onResize)
  document.addEventListener('mouseup', stopResize)
  e.preventDefault()
  e.stopPropagation()
}

const onResize = (e: any) => {
  if (!isResizing.value) return
  
  const deltaX = e.clientX - resizeStart.value.x
  const deltaY = e.clientY - resizeStart.value.y
  
  let newWidth = resizeStart.value.width
  let newHeight = resizeStart.value.height
  
  if (resizeDirection.value.includes('e')) {
    newWidth = Math.max(props.minWidth, Math.min(props.maxWidth, resizeStart.value.width + deltaX))
  }
  if (resizeDirection.value.includes('w')) {
    newWidth = Math.max(props.minWidth, Math.min(props.maxWidth, resizeStart.value.width - deltaX))
  }
  if (resizeDirection.value.includes('s')) {
    newHeight = Math.max(props.minHeight, Math.min(props.maxHeight, resizeStart.value.height + deltaY))
  }
  if (resizeDirection.value.includes('n')) {
    newHeight = Math.max(props.minHeight, Math.min(props.maxHeight, resizeStart.value.height - deltaY))
  }
  
  size.value = { width: newWidth, height: newHeight }
  
  if (dialogElement.value) {
    dialogElement.value.style.width = `${newWidth}px`
    const bodyEl = dialogElement.value.querySelector('.el-dialog__body')
    if (bodyEl) {
      bodyEl.style.height = `${newHeight - 120}px`
    }
  }
}

const stopResize = () => {
  isResizing.value = false
  document.removeEventListener('mousemove', onResize)
  document.removeEventListener('mouseup', stopResize)
}
</script>

<style>
/* 弹窗相关样式需要全局生效，因为 el-dialog 渲染的 DOM 不在组件作用域内 */
.resizable-dialog {
  position: fixed;
  transition: none;
  /* 默认居中显示 */
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
  margin: 0;
  border-radius: 8px;
  overflow: hidden;
  box-shadow: 0 6px 20px rgba(16, 31, 52, 0.12);
  /* 最大高度限制在整屏 90% 以内，超出时内容区滚动 */
  max-height: 90vh;
  display: flex;
  flex-direction: column;
}

.resizable-dialog .el-dialog__header {
  margin: 0;
  padding: 14px 20px;
  border-bottom: 1px solid var(--border-color, #e6edf7);
  background: var(--bg-surface, #fff);
  flex-shrink: 0;
}

.resizable-dialog .el-dialog__body {
  padding: 18px 20px;
  flex: 1 1 auto;
  min-height: 0;
  min-width: 0;
  display: flex;
  flex-direction: column;
  /* 滚动交给内层 .dialog-body，这里不再放开溢出，避免滚动条跑到内容区外层 */
  overflow: hidden;
}

.resizable-dialog .el-dialog__footer {
  padding: 12px 20px;
  border-top: 1px solid var(--border-color, #e6edf7);
  background: var(--bg-subtle, #f7f9fc);
  text-align: right;
  flex-shrink: 0;
}

/* 允许穿透时：overlay 和 overlay-dialog 两层铺满视口的容器都要放行鼠标事件，
   再单独让弹窗自身恢复可交互，否则外层 .el-overlay 会拦截所有点击 */
.resizable-dialog-penetrate {
  pointer-events: auto !important;
}

.el-overlay:has(.resizable-dialog-penetrate),
.el-overlay-dialog:has(.resizable-dialog-penetrate) {
  pointer-events: none !important;
}

.resizable-dialog.is-dragging {
  transition: none !important;
  /* 拖拽时清除居中 transform，改用 left/top 定位 */
  transform: none !important;
}

.resizable-dialog.is-maximized {
  left: 0 !important;
  top: 0 !important;
  right: 0 !important;
  bottom: 0 !important;
  width: 100vw !important;
  height: 100vh !important;
  max-width: 100vw !important;
  max-height: 100vh !important;
  margin: 0 !important;
  transform: none !important;
  display: flex !important;
  flex-direction: column !important;
  border-radius: 0;
}

@media (max-width: 768px) {
  .resizable-dialog {
    width: calc(100vw - 24px) !important;
    max-width: none;
    max-height: calc(100dvh - 24px);
  }

  .resizable-dialog .el-dialog__header {
    padding: 12px 16px;
  }

  .resizable-dialog .el-dialog__body {
    padding: 16px;
  }

  .resizable-dialog .el-dialog__footer {
    display: flex;
    gap: 8px;
    padding: 12px 16px;
  }

  .resizable-dialog .el-dialog__footer .el-button {
    flex: 1;
    margin-left: 0;
  }

  .resizable-dialog .dialog-header {
    cursor: default;
  }

  .resizable-dialog .resize-handle {
    display: none;
  }

  .resizable-dialog .el-dialog__body {
    overflow: hidden;
  }

  .resizable-dialog .el-form-item__content {
    min-width: 0;
  }

  .resizable-dialog .dialog-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .resizable-dialog .header-actions {
    flex-shrink: 0;
  }
}

@media (max-width: 600px) {
  .resizable-dialog,
  .resizable-dialog.is-maximized {
    top: 0 !important;
    left: 0 !important;
    right: 0 !important;
    bottom: 0 !important;
    width: 100vw !important;
    height: 100dvh !important;
    max-width: 100vw !important;
    max-height: 100dvh !important;
    margin: 0 !important;
    transform: none !important;
    border-radius: 0 !important;
  }

  .resizable-dialog .el-dialog__header {
    padding-top: calc(12px + env(safe-area-inset-top));
  }

  .resizable-dialog .el-dialog__footer {
    padding-bottom: calc(12px + env(safe-area-inset-bottom));
  }

  .resizable-dialog .header-actions .el-button:first-child {
    display: none;
  }

  .resizable-dialog .el-form-item {
    flex-direction: column;
  }

  .resizable-dialog .el-form-item__label {
    width: auto !important;
    justify-content: flex-start;
    margin-bottom: 6px;
  }

  .resizable-dialog .el-form-item__content {
    width: 100%;
    margin-left: 0 !important;
  }

  .resizable-dialog .el-select,
  .resizable-dialog .el-date-editor,
  .resizable-dialog .el-input-number,
  .resizable-dialog .el-textarea {
    width: 100% !important;
    max-width: 100%;
  }

  .resizable-dialog .el-dialog__footer {
    flex-wrap: wrap;
  }

  .resizable-dialog .el-dialog__footer .el-button {
    min-width: 0;
    padding-left: 12px;
    padding-right: 12px;
  }
}
</style>

<style scoped>
.dialog-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  cursor: move;
  user-select: none;
  padding: 0 4px;
}

.dialog-title {
  font-size: 15px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.header-actions .el-button {
  padding: 4px;
  font-size: 14px;
}

.dialog-body {
  flex: 1 1 auto;
  min-height: 0;
  min-width: 0;
  width: 100%;
  box-sizing: border-box;
  overflow-y: auto;
  overflow-x: hidden;
}

/* Element Plus 的 el-row(:gutter) 会用负 margin 撑宽自身，在滚动容器里必然多出一条横向滚动条。
   弹窗内统一抹掉负 margin（列的左右 padding 仍在，间距效果不变）。 */
.dialog-body :deep(.el-row) {
  margin-left: 0 !important;
  margin-right: 0 !important;
}

/* 调整大小手柄：保持透明（仅保留可拖拽的交互热区与光标），不再显示蓝色方块 */
.resize-handle {
  position: absolute;
  width: 10px;
  height: 10px;
  background: transparent;
  opacity: 0;
  z-index: 10;
}

.resize-handle-se {
  right: 0;
  bottom: 0;
  cursor: se-resize;
}

.resize-handle-sw {
  left: 0;
  bottom: 0;
  cursor: sw-resize;
}

.resize-handle-ne {
  right: 0;
  top: 0;
  cursor: ne-resize;
}

.resize-handle-nw {
  left: 0;
  top: 0;
  cursor: nw-resize;
}
</style>
