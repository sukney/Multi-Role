<template>
  <el-popover
    v-model:visible="popoverVisible"
    placement="bottom-end"
    :width="380"
    trigger="click"
    popper-class="message-bell-popover"
    @show="syncSummary"
  >
    <template #reference>
      <el-badge :value="unreadCount" :max="99" :hidden="unreadCount === 0" class="message-bell-badge">
        <el-button circle text :aria-label="t('message.bellTitle')" class="message-bell-button">
          <el-icon :size="19"><Bell /></el-icon>
          <span class="connection-dot" :class="connected ? 'is-online' : 'is-offline'" :title="connected ? '' : t('message.bellConnectionLost')"></span>
        </el-button>
      </el-badge>
    </template>

    <div class="bell-panel">
      <div class="bell-header">
        <span class="bell-title">{{ t('message.bellTitle') }}</span>
        <span class="bell-unread">{{ t('message.bellUnread', { count: unreadCount }) }}</span>
      </div>
      <div v-loading="loading" class="bell-list">
        <el-empty v-if="!recent.length" :description="t('message.bellEmpty')" :image-size="56" />
        <div
          v-for="item in recent"
          :key="item.id"
          class="bell-item"
          :class="{ unread: !item.readAt }"
          @click="openMessage(item)"
        >
          <span v-if="!item.readAt" class="unread-dot"></span>
          <div class="bell-item-body">
            <div class="bell-item-title">{{ item.title }}</div>
            <div class="bell-item-meta">{{ fmtTime(item.createdAt) }}</div>
          </div>
        </div>
      </div>
      <div class="bell-footer">
        <el-button link type="primary" @click="viewAll">{{ t('message.bellViewAll') }}</el-button>
      </div>
    </div>
  </el-popover>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Bell } from '@element-plus/icons-vue'
import { ElNotification } from 'element-plus'
import { t } from '@shared/i18n'
import { fmtTime } from '@shared/utils/format'
import { getMessages, getUnreadCount, type MessageView } from '../api/modules/base/message'
import { MessageRealtimeClient, type MessageRealtimeEvent } from '../api/message-ws'

/** 收件箱内已读/隐藏等操作后派发，铃铛据此立即刷新。 */
const MESSAGE_CHANGED_EVENT = 'platform-message-changed'

const router = useRouter()
const popoverVisible = ref(false)
const loading = ref(false)
const connected = ref(false)
const unreadCount = ref(0)
const recent = ref<MessageView[]>([])
let client: MessageRealtimeClient | null = null
let syncing: Promise<void> | null = null

async function syncSummary() {
  if (syncing) return syncing
  syncing = (async () => {
    loading.value = true
    try {
      const [countPage, messagePage] = await Promise.all([
        getUnreadCount(),
        getMessages({ page: 1, pageSize: 5, sortBy: 'createdAt', sortOrder: 'desc' })
      ])
      unreadCount.value = countPage.count
      recent.value = messagePage.items || []
    } catch {
      // 未登录或无权限时静默，铃铛不阻断壳渲染。
    } finally {
      loading.value = false
      syncing = null
    }
  })()
  return syncing
}

function notifyCreated(event: MessageRealtimeEvent) {
  const type = event.level === 'critical' ? 'error' : event.level === 'warning' ? 'warning' : 'info'
  ElNotification({
    title: event.title || t('message.bellNewMessage'),
    message: typeof event.content === 'string' ? event.content : '',
    type,
    duration: 5000
  })
}

function handleEvent(event: MessageRealtimeEvent) {
  if (event.type === 'message.created') {
    notifyCreated(event)
  }
  // 已读 / 全部已读 / 撤回都会改变未读数，统一 resync。
  void syncSummary()
}

function openMessage(item: MessageView) {
  popoverVisible.value = false
  void router.push({ path: '/messages', query: { messageId: item.id } })
}

function viewAll() {
  popoverVisible.value = false
  void router.push('/messages')
}

function onLocalChanged() {
  void syncSummary()
}

onMounted(() => {
  void syncSummary()
  client = new MessageRealtimeClient({
    onEvent: handleEvent,
    onSync: () => void syncSummary(),
    onState: (state) => {
      connected.value = state
    }
  })
  client.start()
  window.addEventListener(MESSAGE_CHANGED_EVENT, onLocalChanged)
})

onBeforeUnmount(() => {
  window.removeEventListener(MESSAGE_CHANGED_EVENT, onLocalChanged)
  client?.stop()
  client = null
})
</script>

<style scoped>
.message-bell-badge { display: inline-flex; align-items: center; }
.message-bell-button { position: relative; }
.connection-dot {
  position: absolute; right: 6px; bottom: 6px; width: 8px; height: 8px; border-radius: 50%;
  border: 1px solid var(--el-bg-color);
}
.connection-dot.is-online { background: var(--el-color-success); }
.connection-dot.is-offline { background: var(--el-color-info); }
.bell-panel { margin: -12px; }
.bell-header { display: flex; align-items: center; justify-content: space-between; padding: 12px 14px; border-bottom: 1px solid var(--el-border-color-lighter); }
.bell-title { font-weight: 600; }
.bell-unread { font-size: 12px; color: var(--el-text-color-secondary); }
.bell-list { max-height: 340px; overflow-y: auto; }
.bell-item { display: flex; gap: 8px; padding: 10px 14px; cursor: pointer; border-bottom: 1px solid var(--el-border-color-extra-light); }
.bell-item:hover { background: var(--el-fill-color-light); }
.bell-item.unread .bell-item-title { font-weight: 600; }
.unread-dot { flex: 0 0 7px; width: 7px; height: 7px; margin-top: 6px; border-radius: 50%; background: var(--el-color-danger); }
.bell-item-body { min-width: 0; }
.bell-item-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
.bell-item-meta { margin-top: 3px; font-size: 12px; color: var(--el-text-color-secondary); }
.bell-footer { padding: 8px 14px; text-align: center; border-top: 1px solid var(--el-border-color-lighter); }
</style>
