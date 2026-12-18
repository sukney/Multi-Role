<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">{{ t('menus.platform_message_deliveries') }}</div>
    </template>

    <DataTable :filter-panel="false"
      ref="tableRef"
      :columns="columns"
      :fetch="fetchDeliveries"
      storage-key="platform.message-deliveries"
      :title="t('menus.platform_message_deliveries')"
      :params="queryParams"
      io-base="/message-deliveries"
    >
      <template #toolbar>
        <el-select v-model="status" :placeholder="t('message.deliveryStatus')" clearable style="width: 150px">
          <el-option v-for="item in statuses" :key="item" :label="t(`message.delivery_${item}`)" :value="item" />
        </el-select>
        <el-select v-model="channel" :placeholder="t('message.channel')" clearable style="width: 160px; margin-left: 8px">
          <el-option v-for="item in channels" :key="item" :label="channelLabel(item)" :value="item" />
        </el-select>
      </template>
      <template #search="{ keyword, setKeyword, search }">
        <div class="delivery-search">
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
      <template #cell-channel="{ row }: any">{{ channelLabel(row.channel) }}</template>
      <template #cell-status="{ row }: any">
        <el-tag :type="statusTag(row.status)" effect="light">{{ t(`message.delivery_${row.status}`) }}</el-tag>
      </template>
      <template #cell-attempts="{ row }: any">{{ row.attempts }}</template>
      <template #cell-lastError="{ row }: any">
        <span class="error-text" :title="row.lastError">{{ row.lastError || '-' }}</span>
      </template>
      <template #cell-createdAt="{ row }: any">{{ fmtTime(row.createdAt) }}</template>
      <template #actions="{ row }: any">
        <el-button link type="primary" @click="openLogs(row)">{{ t('message.viewLogs') }}</el-button>
        <el-button
          v-if="row.status === 'failed' || row.status === 'retry'"
          v-permission="'message:delivery'"
          link
          type="warning"
          :loading="retryingId === row.id"
          @click="retry(row)"
        >
          {{ t('message.retry') }}
        </el-button>
      </template>
    </DataTable>

    <el-dialog v-model="logsVisible" :title="t('message.deliveryLogs')" width="900px" destroy-on-close>
      <el-table :data="logs" v-loading="logsLoading" border size="small" row-key="id">
        <el-table-column type="expand">
          <template #default="{ row }: any">
            <div class="log-preview">
              <div class="preview-block">
                <div class="preview-label">{{ t('message.requestPreview') }}</div>
                <pre>{{ row.requestPreview || '-' }}</pre>
              </div>
              <div class="preview-block">
                <div class="preview-label">{{ t('message.responsePreview') }}</div>
                <pre>{{ row.responsePreview || '-' }}</pre>
              </div>
            </div>
          </template>
        </el-table-column>
        <el-table-column prop="attemptNo" :label="t('message.attemptNo')" width="90" />
        <el-table-column prop="status" :label="t('message.deliveryStatus')" width="110">
          <template #default="{ row }: any">
            <el-tag :type="statusTag(row.status)" size="small">{{ t(`message.delivery_${row.status}`) }}</el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="httpStatus" :label="t('message.httpStatus')" width="90" />
        <el-table-column prop="durationMs" :label="t('message.durationMs')" width="100" />
        <el-table-column prop="errorCode" :label="t('message.errorCode')" width="140" show-overflow-tooltip />
        <el-table-column prop="errorMessage" :label="t('message.errorMessage')" min-width="200" show-overflow-tooltip />
        <el-table-column prop="createdAt" :label="t('message.time')" width="170">
          <template #default="{ row }: any">{{ fmtTime(row.createdAt) }}</template>
        </el-table-column>
      </el-table>
    </el-dialog>
  </el-card>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Search } from '@element-plus/icons-vue'
import DataTable from '@shared/components/DataTable.vue'
import type { TableColumn } from '@shared/types/table'
import { fmtTime, localDateRangeToUtc, recentMonthRange } from '@shared/utils/format'
import { t } from '@shared/i18n'
import {
  getDeliveryLogs,
  getMessageDeliveries,
  retryDelivery,
  type DeliveryLogView,
  type DeliveryView
} from '../../../api/modules/base/message'

const tableRef = ref<any>()
const status = ref('')
const channel = ref('')
const createdRange = ref<[string, string]>(recentMonthRange())
const statuses = ['pending', 'sending', 'retry', 'success', 'failed', 'skipped']
const channels = ['inapp', 'wecom', 'dingtalk', 'sms', 'miniapp']
const logsVisible = ref(false)
const logsLoading = ref(false)
const logs = ref<DeliveryLogView[]>([])
const retryingId = ref<string | null>(null)

const queryParams = computed(() => {
  const range = localDateRangeToUtc(createdRange.value)
  return {
    status: status.value || undefined,
    channel: channel.value || undefined,
    createdAtStart: range?.[0],
    createdAtEnd: range?.[1]
  }
})

const columns: TableColumn[] = [
  { prop: 'title', label: t('message.title'), minWidth: 200, overflow: true },
  { prop: 'channel', label: t('message.channel'), width: 150, slot: 'channel' },
  { prop: 'status', label: t('message.deliveryStatus'), width: 110, slot: 'status' },
  { prop: 'attempts', label: t('message.attempts'), width: 90, slot: 'attempts' },
  { prop: 'lastError', label: t('message.lastError'), minWidth: 200, slot: 'lastError', overflow: true },
  { prop: 'createdAt', label: t('message.time'), width: 170, slot: 'createdAt' },
  { prop: 'actions', label: t('common.actions'), action: true, width: 170, fixed: 'right' }
]

const fetchDeliveries = (query: any) => getMessageDeliveries(query)

function channelLabel(value: string) {
  return ({
    inapp: t('message.channelInapp'),
    wecom: t('settings.wecom'),
    dingtalk: t('settings.dingtalk'),
    sms: t('settings.sms'),
    miniapp: t('message.channelMiniapp')
  } as Record<string, string>)[value] || value
}

function statusTag(value: string) {
  return ({
    pending: 'info',
    sending: 'warning',
    retry: 'warning',
    success: 'success',
    failed: 'danger',
    skipped: 'info'
  } as Record<string, any>)[value] || 'info'
}

async function openLogs(row: DeliveryView) {
  logsVisible.value = true
  logsLoading.value = true
  logs.value = []
  try {
    logs.value = await getDeliveryLogs(row.id)
  } finally {
    logsLoading.value = false
  }
}

async function retry(row: DeliveryView) {
  await ElMessageBox.confirm(t('message.retryConfirm', { title: row.title }), t('common.confirm'), { type: 'warning' })
  retryingId.value = row.id
  try {
    const result = await retryDelivery(row.id)
    ElMessage.success(t('message.retrySuccess', { status: result.status }))
    tableRef.value?.reload()
  } finally {
    retryingId.value = null
  }
}
</script>

<style scoped>
.card-header { font-weight: 600; }
.delivery-search { display: flex; align-items: center; gap: 8px; flex-wrap: nowrap; }
.delivery-search :deep(.el-date-picker) { width: 240px; flex: 0 0 auto; }
.delivery-search :deep(.el-input) { width: 200px; flex: 0 0 auto; }
.error-text { display: inline-block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--el-color-danger); }
.log-preview { padding: 8px 16px 16px; }
.preview-block { margin-bottom: 12px; }
.preview-label { font-weight: 600; margin-bottom: 6px; color: var(--el-text-color-secondary); }
.preview-block pre { margin: 0; padding: 10px; max-height: 220px; overflow: auto; white-space: pre-wrap; word-break: break-all; background: var(--bg-subtle); border-radius: 6px; font-size: 12px; }
</style>
