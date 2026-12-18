<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_scheduled_tasks') }}</span>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchTasks"
      storage-key="platform.scheduled-tasks"
      :title="t('menus.platform_scheduled_tasks')"
      io-base="/scheduled-tasks"
    >
      <template #cell-last_status="{ row }: any">
        <el-tag v-if="row.last_status" :type="statusTag(row.last_status)" effect="light">
          {{ row.last_status === 'success' ? t('status.success') : t('status.failed') }}
        </el-tag>
        <span v-else class="muted">{{ t('status.notExecuted') }}</span>
      </template>
      <template #actions="{ row }: any">
        <el-button v-permission="'scheduler:manage'" link type="primary" @click="openEdit(row)">{{ t('actions.editCron') }}</el-button>
        <el-button link type="primary" @click="openLogs(row)">{{ t('actions.viewLogs') }}</el-button>
      </template>
    </DataTable>

    <div class="page-tip" style="margin: 12px 0 0">
      {{ t('scheduledTask.pageTip') }}
    </div>
  </el-card>

  <!-- 编辑 cron 对话框 -->
  <ResizableDialog v-model="dialogVisible" :title="t('actions.editCron')" width="480px" @closed="onDialogClosed">
    <el-form ref="formRef" :model="form" :rules="rules" label-width="90px">
      <el-form-item :label="t('scheduledTask.task')">
        <span>{{ editingName }}</span>
      </el-form-item>
      <el-form-item label="Cron" prop="cron">
        <el-input v-model="form.cron" :placeholder="t('scheduledTask.cronPlaceholder')" />
        <div class="form-tip">
          {{ t('scheduledTask.cronHint') }} <code>0 * * * * *</code>（{{ t('scheduledTask.everyMinute') }}）、
          <code>0 0 3 * * *</code>（{{ t('scheduledTask.dailyAtThree') }}）。
        </div>
      </el-form-item>
      <el-form-item :label="t('scheduledTask.commonPresets')">
        <div class="preset-row">
          <el-button
            v-for="p in presets"
            :key="p.cron"
            size="small"
            text
            bg
            @click="form.cron = p.cron"
          >
            {{ p.label }}
          </el-button>
        </div>
      </el-form-item>
    </el-form>
    <template #footer>
      <el-button @click="dialogVisible = false">{{ t('common.cancel') }}</el-button>
      <el-button type="primary" :loading="saving" @click="save">{{ t('common.save') }}</el-button>
    </template>
  </ResizableDialog>

  <!-- 执行日志对话框 -->
  <ResizableDialog v-model="logsVisible" :title="`${t('common.executionLogs')} · ${logsTaskName}`" width="900px">
    <DataTable
      ref="logTableRef"
      v-if="logsVisible"
      :key="logsTaskId"
      class="log-table"
      :columns="logColumns"
      :fetch="fetchLogs"
      storage-key="platform.scheduled-task-logs"
      :title="t('common.executionLogs')"
      max-height="64vh"
      min-height="46vh"
    >
      <template #toolbar>
        <div class="log-filter">
          <span class="log-filter-label">{{ t('filter.startDate') }}</span>
          <el-date-picker
            v-model="logRange"
            type="daterange"
            value-format="YYYY-MM-DD"
            :range-separator="t('filter.to')"
            :start-placeholder="t('filter.startDate')"
            :end-placeholder="t('filter.endDate')"
            :shortcuts="logShortcuts"
            :clearable="false"
            style="width: 240px"
            @change="onLogRangeChange"
          />
        </div>
      </template>
      <template #cell-log_status="{ row }: any">
        <el-tag :type="statusTag(row.status)" effect="light">
          {{ row.status === 'success' ? t('status.success') : t('status.failed') }}
        </el-tag>
      </template>
    </DataTable>
  </ResizableDialog>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import { getScheduledTasks, getScheduledTaskLogs, updateScheduledTask } from '../../../api'
import type { TableColumn } from '@shared/types/table'
import { fmtTime, localDateRangeToUtc } from '@shared/utils/format'
import { t } from '@shared/i18n'

const tableRef = ref()
const saving = ref(false)
const dialogVisible = ref(false)
const editingId = ref<any>(null)
const editingName = ref('')
const formRef = ref()
const form = reactive({ cron: '' })

const logsVisible = ref(false)
const logsTaskId = ref<any>(null)
const logsTaskName = ref('')
const logTableRef = ref()

// 日志开始日期区间（YYYY-MM-DD）；默认今天，命中分区键触发分区裁剪
function todayStr() {
  const d = new Date()
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}
function shiftDays(n: number) {
  const d = new Date()
  d.setDate(d.getDate() + n)
  const p = (m: number) => String(m).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}
const logRange = ref<[string, string] | null>([todayStr(), todayStr()])
const logShortcuts = computed(() => [
  { text: t('filter.today'), value: () => [new Date(), new Date()] },
  { text: t('filter.last7Days'), value: () => [new Date(shiftDays(-6)), new Date()] },
  { text: t('filter.last30Days'), value: () => [new Date(shiftDays(-29)), new Date()] }
])

const presets = computed(() => [
  { label: t('scheduledTask.everyMinute'), cron: '0 * * * * *' },
  { label: t('scheduledTask.every5Minutes'), cron: '0 */5 * * * *' },
  { label: t('scheduledTask.everyHour'), cron: '0 0 * * * *' },
  { label: t('scheduledTask.dailyAtThree'), cron: '0 0 3 * * * *' }
])

const columns: TableColumn[] = [
  { prop: 'name', label: '任务名称', minWidth: 140 },
  { prop: 'code', label: '编码', minWidth: 160 },
  { prop: 'description', label: '说明', minWidth: 220, overflow: true },
  { prop: 'cron', label: 'Cron', minWidth: 130 },
  {
    prop: 'last_status',
    label: '最近结果',
    width: 100,
    align: 'center',
    slot: 'last_status',
    filterType: 'enum',
    filterOptions: [
      { label: '成功', value: 'success' },
      { label: '失败', value: 'failed' }
    ]
  },
  { prop: 'last_run_at', label: '最近执行', minWidth: 160, formatter: (row: any) => fmtTime(row.last_run_at) },
  { prop: 'next_run', label: '下次执行', minWidth: 160, formatter: (row: any) => fmtTime(row.next_run), sortable: false, filterable: false },
  { prop: 'actions', label: '操作', width: 170, action: true }
]

const logColumns: TableColumn[] = [
  { prop: 'status', label: '结果', width: 90, align: 'center', slot: 'log_status' },
  { prop: 'started_at', label: '开始时间', minWidth: 160, formatter: (row: any) => fmtTime(row.started_at) },
  { prop: 'finished_at', label: '结束时间', minWidth: 160, formatter: (row: any) => fmtTime(row.finished_at) },
  { prop: 'duration_ms', label: '耗时(ms)', width: 110, align: 'right' },
  { prop: 'message', label: '信息', minWidth: 260, overflow: true, sortable: false, filterable: false }
]

const rules = computed(() => ({
  cron: [{ required: true, message: t('scheduledTask.cronRequired'), trigger: 'blur' }]
}))

function statusTag(status?: string | null) {
  if (status === 'success') return 'success'
  if (status === 'failed') return 'danger'
  return 'info'
}

const fetchTasks = (q: any) => getScheduledTasks(q)

/** 关闭弹窗即丢弃未保存的 cron，下次打开重新取行值。 */
function onDialogClosed() {
  form.cron = ''
  editingId.value = null
  editingName.value = ''
  formRef.value?.clearValidate()
}

function openEdit(row: any) {
  editingId.value = row.id
  editingName.value = `${row.name} (${row.code})`
  form.cron = row.cron
  dialogVisible.value = true
}

async function save() {
  await formRef.value.validate()
  saving.value = true
  try {
    await updateScheduledTask(editingId.value, { cron: form.cron })
    ElMessage.success(t('scheduledTask.cronUpdated'))
    dialogVisible.value = false
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示（含后端非法表达式校验）
  } finally {
    saving.value = false
  }
}

function openLogs(row: any) {
  logsTaskId.value = row.id
  logsTaskName.value = row.name
  logRange.value = [todayStr(), todayStr()]
  logsVisible.value = true
}

function onLogRangeChange() {
  logTableRef.value?.reload()
}

const fetchLogs = (q: any) => {
  const utcRange = localDateRangeToUtc(logRange.value)
  return getScheduledTaskLogs(logsTaskId.value, {
    ...q,
    startFrom: utcRange?.[0],
    startTo: utcRange?.[1]
  })
}
</script>

<style scoped>
.muted {
  color: #909399;
}
.preset-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.form-tip {
  font-size: 12px;
  color: #909399;
  line-height: 1.5;
  margin-top: 4px;
}
.form-tip code {
  background: var(--el-fill-color-lighter);
  border: 1px solid var(--el-border-color-lighter);
  color: var(--el-text-color-regular);
  padding: 1px 6px;
  border-radius: 3px;
  font-size: 12px;
}
.log-filter {
  display: flex;
  align-items: center;
  gap: 8px;
}
.log-filter-label {
  font-size: 13px;
  color: #606266;
}
/* 日志表格的关键字输入框收窄，保证与日期/按钮排成一行 */
.log-table :deep(.dt-keyword-input) {
  width: 140px;
}
</style>
