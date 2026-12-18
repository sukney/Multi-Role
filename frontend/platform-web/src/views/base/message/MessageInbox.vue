<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_message_center') }}</span>
        <div class="header-actions">
          <el-button type="primary" :loading="reading" @click="readAll">{{ t('message.markAllRead') }}</el-button>
        </div>
      </div>
    </template>

    <DataTable :filter-panel="false"
      ref="tableRef"
      :columns="columns"
      :fetch="fetchMessages"
      storage-key="platform.messages"
      :title="t('menus.platform_message_center')"
      :params="queryParams"
      io-base="/messages"
    >
      <template #toolbar>
        <el-select v-model="readStatus" :placeholder="t('message.readStatus')" clearable style="width: 150px">
          <el-option :label="t('message.all')" value="" />
          <el-option :label="t('message.unread')" value="unread" />
          <el-option :label="t('message.read')" value="read" />
        </el-select>
        <el-select v-model="category" :placeholder="t('message.category')" clearable style="width: 150px; margin-left: 8px">
          <el-option :label="t('message.all')" value="" />
          <el-option v-for="item in categories" :key="item" :label="t(`message.category_${item}`)" :value="item" />
        </el-select>
      </template>
      <template #search="{ keyword, setKeyword, search }">
        <div class="message-search">
          <el-date-picker
            v-model="createdRange"
            type="daterange"
            value-format="YYYY-MM-DD"
            unlink-panels
            :range-separator="t('filter.to')"
            :start-placeholder="t('message.recentMonth')"
            :end-placeholder="t('filter.endDate')"
            clearable
          />
          <el-input
            :model-value="keyword"
            :placeholder="t('table.keyword')"
            clearable
            :prefix-icon="Search"
            @update:model-value="setKeyword"
            @keyup.enter="search"
            @clear="search"
          />
          <el-button type="primary" :icon="Search" @click="search">{{ t('common.query') }}</el-button>
        </div>
      </template>
      <template #cell-title="{ row }: any">
        <span class="title-cell" :class="{ unread: !row.readAt }">
          <span v-if="!row.readAt" class="unread-dot"></span>
          <span class="title-text">{{ row.title }}</span>
        </span>
      </template>
      <template #cell-category="{ row }: any">
        {{ categoryLabel(row.category) }}
      </template>
      <template #cell-level="{ row }: any">
        <el-tag :type="levelTag(row.level || 'info')" effect="light">{{ t(`message.level_${row.level || 'info'}`) }}</el-tag>
      </template>
      <template #cell-readAt="{ row }: any">
        <el-tag :type="row.readAt ? 'info' : 'warning'" effect="light">
          {{ row.readAt ? t('message.read') : t('message.unread') }}
        </el-tag>
      </template>
      <template #cell-createdAt="{ row }: any">{{ fmtTime(row.createdAt) }}</template>
      <template #actions="{ row }: any">
        <el-button link type="primary" @click="openMessage(row)">{{ t('message.view') }}</el-button>
        <el-button link type="danger" @click="hide(row)">{{ t('message.hide') }}</el-button>
      </template>
    </DataTable>

    <el-drawer v-model="detailVisible" :title="detail?.title || t('message.detail')" size="520px" destroy-on-close>
      <template v-if="detail">
        <el-descriptions :column="1" border>
          <el-descriptions-item :label="t('message.category')">{{ categoryLabel(detail.category) }}</el-descriptions-item>
          <el-descriptions-item :label="t('message.sender')">{{ detail.senderName || '-' }}</el-descriptions-item>
          <el-descriptions-item :label="t('message.time')">{{ fmtTime(detail.createdAt) }}</el-descriptions-item>
          <el-descriptions-item :label="t('message.bizType')">{{ detail.bizType || '-' }}</el-descriptions-item>
        </el-descriptions>
        <div class="message-content">{{ detail.content }}</div>
        <el-button v-if="detail.jumpUrl" type="primary" link @click="openJump(detail.jumpUrl)">
          {{ t('message.openRelated') }}
        </el-button>
      </template>
      <template #footer>
        <el-button @click="detailVisible = false">{{ t('actions.close') }}</el-button>
        <el-button v-if="detail && !detail.readAt" type="primary" :loading="reading" @click="readOne(detail)">
          {{ t('message.markRead') }}
        </el-button>
      </template>
    </el-drawer>
  </el-card>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Search } from '@element-plus/icons-vue'
import { useRoute, useRouter } from 'vue-router'
import DataTable from '@shared/components/DataTable.vue'
import type { TableColumn } from '@shared/types/table'
import { fmtTime, localDateRangeToUtc, recentMonthRange } from '@shared/utils/format'
import { t } from '@shared/i18n'
import {
  getMessage,
  getMessages,
  hideMessage,
  markAllMessagesRead,
  markMessageRead,
  type MessageView
} from '../../../api/modules/base/message'

/** 收件箱已读/隐藏等操作后通知顶栏铃铛刷新未读数。 */
const MESSAGE_CHANGED_EVENT = 'platform-message-changed'

const route = useRoute()
const router = useRouter()
const tableRef = ref<any>()
const readStatus = ref('')
const category = ref('')
const createdRange = ref<[string, string]>(recentMonthRange())
const categories = ['system', 'announcement', 'todo']
const reading = ref(false)
const detailVisible = ref(false)
const detail = ref<MessageView | null>(null)

const queryParams = computed(() => {
  const range = localDateRangeToUtc(createdRange.value)
  return {
    readStatus: readStatus.value || undefined,
    category: category.value || undefined,
    createdAtStart: range?.[0],
    createdAtEnd: range?.[1]
  }
})

const columns: TableColumn[] = [
  { prop: 'title', label: t('message.title'), minWidth: 240, slot: 'title', overflow: true },
  { prop: 'category', label: t('message.category'), width: 140, slot: 'category' },
  { prop: 'level', label: t('message.level'), width: 100, slot: 'level' },
  { prop: 'senderName', label: t('message.sender'), width: 140 },
  { prop: 'readAt', label: t('message.readStatus'), width: 110, slot: 'readAt' },
  { prop: 'createdAt', label: t('message.time'), width: 170, slot: 'createdAt' },
  { prop: 'actions', label: t('common.actions'), action: true, width: 130, fixed: 'right' }
]

const fetchMessages = (query: any) => getMessages(query)

const levelTag = (level: string) =>
  ({ info: 'info', warning: 'warning', critical: 'danger' }[level] || 'info') as any

const categoryLabel = (value?: string) =>
  value && categories.includes(value) ? t(`message.category_${value}`) : (value || '-')

function notifyChanged() {
  window.dispatchEvent(new CustomEvent(MESSAGE_CHANGED_EVENT))
}

async function openMessage(row: MessageView) {
  // 详情接口读时自动置已读；返回最新详情用于抽屉展示。
  const message = await getMessage(row.id)
  if (!message.readAt) {
    message.readAt = new Date().toISOString()
    row.readAt = message.readAt
    notifyChanged()
    tableRef.value?.reload()
  }
  detail.value = message
  detailVisible.value = true
}

async function readOne(row: MessageView) {
  reading.value = true
  try {
    await markMessageRead(row.id)
    const readAt = new Date().toISOString()
    row.readAt = readAt
    if (detail.value?.id === row.id) detail.value.readAt = readAt
    notifyChanged()
    tableRef.value?.reload()
    ElMessage.success(t('message.markReadSuccess'))
  } finally {
    reading.value = false
  }
}

async function readAll() {
  reading.value = true
  try {
    await markAllMessagesRead({})
    notifyChanged()
    tableRef.value?.reload()
    ElMessage.success(t('message.markAllReadSuccess'))
  } finally {
    reading.value = false
  }
}

async function hide(row: MessageView) {
  await ElMessageBox.confirm(t('message.hideConfirm'), t('common.confirm'), { type: 'warning' })
  await hideMessage(row.id)
  notifyChanged()
  tableRef.value?.reload()
}

function openJump(url: string) {
  if (/^https?:\/\//i.test(url)) {
    window.open(url, '_blank', 'noopener,noreferrer')
  } else if (url.startsWith('/')) {
    void router.push(url)
  }
}

watch(
  () => route.query.messageId,
  async (id) => {
    if (id) await openMessage({ id: String(id) } as MessageView)
  },
  { immediate: true }
)
</script>

<style scoped>
.card-header { display: flex; align-items: center; justify-content: space-between; gap: 16px; font-weight: 600; }
.header-actions { display: flex; gap: 8px; }
.message-search { display: flex; align-items: center; gap: 8px; flex-wrap: nowrap; }
.message-search :deep(.el-date-picker) { width: 240px; flex: 0 0 auto; }
.message-search :deep(.el-input) { width: 200px; flex: 0 0 auto; }
.title-cell { display: inline-flex; align-items: center; gap: 8px; min-width: 0; }
.title-cell.unread .title-text { font-weight: 600; color: var(--el-text-color-primary); }
.unread-dot { flex: 0 0 7px; width: 7px; height: 7px; border-radius: 50%; background: var(--el-color-danger); }
.title-text { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.message-content { margin: 22px 0; padding: 18px; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.8; background: var(--bg-subtle); border-radius: 8px; }
</style>
