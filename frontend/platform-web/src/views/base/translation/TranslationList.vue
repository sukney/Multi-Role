<template>
  <el-card shadow="never" class="page-card translation-page">
    <template #header>
      <div class="card-header">
        <span>{{ t('translation.title') }}</span>
      </div>
    </template>

    <p class="page-tip translation-description">{{ t('translation.description') }}</p>

    <div class="stats-grid">
      <div v-for="stat in stats" :key="stat.key" class="stat-card" :class="`stat-${stat.key}`">
        <span class="stat-label">{{ stat.label }}</span>
        <strong class="stat-value">{{ stat.value }}</strong>
      </div>
    </div>

    <div class="provider-panel">
      <div class="provider-title">
        <span>{{ t('translation.serviceStatus') }}</span>
        <el-tag :type="overview.provider_ready ? 'success' : 'info'" size="small" effect="light">
          {{ overview.provider_ready ? t('translation.providerReady') : t('translation.providerMissing') }}
        </el-tag>
        <el-tag :type="overview.auto_translate ? 'success' : 'warning'" size="small" effect="light">
          {{ t('translation.autoTranslate') }}: {{ overview.auto_translate ? t('common.enabled') : t('common.disabled') }}
        </el-tag>
      </div>
      <div class="provider-details">
        <span><b>{{ t('translation.baseUrl') }}:</b> {{ overview.base_url || '-' }}</span>
        <span><b>{{ t('translation.model') }}:</b> {{ overview.model || '-' }}</span>
        <span><b>{{ t('translation.timeout') }}:</b> {{ overview.timeout_seconds }}{{ t('translation.seconds') }}</span>
      </div>
    </div>

    <DataTable :filter-panel="false"
      ref="tableRef"
      :columns="columns"
      :fetch="fetchTranslations"
      :params="tableParams"
      storage-key="platform.translations"
      :title="t('translation.title')"
      :filterable="false"
      :exportable="false"
      min-height="430px"
    >
      <template #toolbar>
        <el-button v-permission="'translation:manage'" type="primary" :icon="Plus" @click="openCreate">
          {{ t('translation.create') }}
        </el-button>
        <el-button
          v-permission="'translation:manage'"
          :icon="MagicStick"
          :loading="batchLoading"
          :disabled="!overview.provider_ready || overview.pending + overview.failed === 0"
          @click="translatePending"
        >
          {{ t('translation.batchTranslate') }}
        </el-button>
        <el-button v-permission="'translation:manage'" :icon="Refresh" :loading="cacheLoading" @click="refreshCache">
          {{ t('translation.refreshCache') }}
        </el-button>
      </template>

      <template #search="{ keyword, setKeyword, search }">
        <el-input
          :model-value="keyword"
          class="translation-search"
          :placeholder="t('translation.searchSource')"
          clearable
          :prefix-icon="Search"
          @update:model-value="setKeyword"
          @keyup.enter="search"
          @clear="search"
        />
        <el-select v-model="statusFilter" :placeholder="t('translation.filterStatus')" class="filter-select" clearable>
          <el-option :label="t('translation.allStatuses')" value="" />
          <el-option :label="t('translation.pendingStatus')" value="pending" />
          <el-option :label="t('translation.translatedStatus')" value="translated" />
          <el-option :label="t('translation.failedStatus')" value="failed" />
        </el-select>
        <el-select v-model="enabledFilter" :placeholder="t('translation.filterEnabled')" class="filter-select" clearable>
          <el-option :label="t('translation.allEnabled')" value="" />
          <el-option :label="t('translation.enabledOnly')" value="enabled" />
          <el-option :label="t('translation.disabledOnly')" value="disabled" />
        </el-select>
      </template>

      <template #cell-source_text="{ row }: any">
        <span class="source-text">{{ row.source_text }}</span>
      </template>
      <template #cell-translated_text="{ row }: any">
        <span v-if="row.translated_text" class="translated-text">{{ row.translated_text }}</span>
        <span v-else class="muted">-</span>
      </template>
      <template #cell-status="{ row }: any">
        <el-tag :type="statusTagType(row.status)" size="small" effect="light">{{ statusLabel(row.status) }}</el-tag>
        <el-tooltip v-if="row.status === 'failed' && row.last_error" :content="row.last_error" placement="top">
          <span class="error-hint">{{ truncateError(row.last_error) }}</span>
        </el-tooltip>
      </template>
      <template #cell-provider="{ row }: any">{{ providerLabel(row.provider) }}</template>
      <template #cell-enabled="{ row }: any">
        <el-switch
          v-model="row.enabled"
          :loading="row._switching"
          :disabled="!canManage"
          @change="(value: any) => toggleEnabled(row, value)"
        />
      </template>
      <template #cell-updated_at="{ row }: any">{{ fmtTime(row.updated_at) }}</template>
      <template #actions="{ row }: any">
        <el-button v-permission="'translation:manage'" link type="primary" @click="openEdit(row)">
          {{ t('common.edit') }}
        </el-button>
        <el-button
          v-permission="'translation:manage'"
          link
          type="primary"
          :loading="translatingId === row.id"
          :disabled="!overview.provider_ready"
          @click="translateOne(row)"
        >
          {{ t('translation.aiTranslate') }}
        </el-button>
        <el-button v-permission="'translation:manage'" link type="danger" @click="remove(row)">
          {{ t('common.delete') }}
        </el-button>
      </template>
    </DataTable>
  </el-card>

  <ResizableDialog
    v-model="dialogVisible"
    :title="isEdit ? t('translation.edit') : t('translation.create')"
    width="640px"
    destroy-on-close
    @closed="onDialogClosed"
  >
    <el-form ref="formRef" :model="form" :rules="rules" label-width="100px">
      <el-form-item :label="t('translation.sourceText')" prop="source_text">
        <el-input
          v-model="form.source_text"
          type="textarea"
          :rows="3"
          :disabled="isEdit"
          :placeholder="t('translation.sourcePlaceholder')"
          maxlength="4000"
          show-word-limit
        />
        <div class="form-tip">{{ t('translation.templateHint') }}</div>
      </el-form-item>
      <el-form-item :label="t('translation.targetLanguage')">
        <el-input model-value="English (en)" disabled />
      </el-form-item>
      <el-form-item :label="t('translation.translatedText')" prop="translated_text">
        <el-input
          v-model="form.translated_text"
          type="textarea"
          :rows="5"
          :placeholder="t('translation.translatedPlaceholder')"
          maxlength="8000"
          show-word-limit
        />
        <div class="form-tip">{{ t('translation.manualHint') }}</div>
      </el-form-item>
      <el-form-item :label="t('common.enabled')">
        <el-switch v-model="form.enabled" />
        <div class="form-tip">{{ t('translation.disabledHint') }}</div>
      </el-form-item>
      <el-alert v-if="!isEdit && !overview.provider_ready" type="info" :closable="false" show-icon :title="t('translation.autoHint')" />
    </el-form>
    <template #footer>
      <el-button @click="dialogVisible = false">{{ t('common.cancel') }}</el-button>
      <el-button type="primary" :loading="saving" @click="save">{{ t('common.save') }}</el-button>
    </template>
  </ResizableDialog>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { MagicStick, Plus, Refresh, Search } from '@element-plus/icons-vue'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import type { TableColumn } from '@shared/types/table'
import { t } from '@shared/i18n'
import { hasPerm } from '@shared/utils/access'
import { fmtTime } from '@shared/utils/format'
import {
  createTranslation,
  deleteTranslation,
  getTranslationOverview,
  getTranslations,
  refreshTranslationCache,
  translatePendingTranslations,
  translateTranslation,
  updateTranslation
} from '../../../api'
import type { Translation, TranslationOverview, TranslationPayload, TranslationStatus } from '../../../types/api'

const tableRef = ref()
const formRef = ref()
const overview = ref<TranslationOverview>({
  total: 0,
  pending: 0,
  translated: 0,
  failed: 0,
  enabled: 0,
  cached: 0,
  auto_translate: false,
  provider_ready: false,
  base_url: '',
  model: '',
  timeout_seconds: 20
})
const statusFilter = ref<TranslationStatus | ''>('')
const enabledFilter = ref<'enabled' | 'disabled' | ''>('')
const translatingId = ref<string>('')
const batchLoading = ref(false)
const cacheLoading = ref(false)
const saving = ref(false)
const dialogVisible = ref(false)
const isEdit = ref(false)
const editingId = ref<string>('')
const form = reactive({
  source_text: '',
  translated_text: '',
  enabled: true,
  target_language: 'en'
})

const canManage = computed(() => hasPerm('translation:manage'))
const tableParams = computed(() => ({
  status: statusFilter.value || undefined,
  targetLanguage: 'en',
  enabled: enabledFilter.value === '' ? undefined : enabledFilter.value === 'enabled'
}))
const stats = computed(() => [
  { key: 'total', label: t('translation.total'), value: overview.value.total },
  { key: 'enabled', label: t('translation.enabled'), value: overview.value.enabled },
  { key: 'cached', label: t('translation.cached'), value: overview.value.cached },
  { key: 'translated', label: t('translation.translated'), value: overview.value.translated },
  { key: 'pending', label: t('translation.pending'), value: overview.value.pending },
  { key: 'failed', label: t('translation.failed'), value: overview.value.failed }
])
const columns = computed<TableColumn[]>(() => [
  { prop: 'source_text', label: t('translation.sourceText'), minWidth: 250, slot: 'source_text' },
  { prop: 'translated_text', label: t('translation.translatedText'), minWidth: 280, slot: 'translated_text', sortable: false },
  { prop: 'status', label: t('translation.status'), width: 160, slot: 'status' },
  { prop: 'provider', label: t('translation.provider'), width: 100, slot: 'provider', sortable: false },
  { prop: 'enabled', label: t('common.enabled'), width: 80, align: 'center', slot: 'enabled', sortable: false },
  { prop: 'updated_at', label: t('translation.updatedAt'), width: 170, slot: 'updated_at', sortable: false },
  { prop: 'actions', label: t('translation.actions'), width: 240, action: true, fixed: 'right' }
])
const rules = {
  source_text: [{ required: true, message: t('translation.requiredSource'), trigger: 'blur' }]
}

function statusLabel(status: TranslationStatus): string {
  if (status === 'translated') return t('translation.translatedStatus')
  if (status === 'failed') return t('translation.failedStatus')
  return t('translation.pendingStatus')
}

function statusTagType(status: TranslationStatus): 'success' | 'warning' | 'danger' {
  if (status === 'translated') return 'success'
  if (status === 'failed') return 'danger'
  return 'warning'
}

function providerLabel(provider?: string | null): string {
  if (provider === 'manual') return t('translation.providerManual')
  if (provider === 'ai-compatible') return t('translation.providerAi')
  return t('translation.providerNone')
}

function truncateError(error: string): string {
  return error.length > 42 ? `${error.slice(0, 42)}…` : error
}

const fetchTranslations = (query: any) => getTranslations(query)

async function loadOverview() {
  overview.value = await getTranslationOverview()
}

function resetForm() {
  form.source_text = ''
  form.translated_text = ''
  form.enabled = true
  form.target_language = 'en'
}

/** 关闭弹窗即丢弃未保存的编辑，下次打开从行数据重建。 */
function onDialogClosed() {
  resetForm()
  editingId.value = ''
  isEdit.value = false
  formRef.value?.clearValidate()
}

function openCreate() {
  isEdit.value = false
  editingId.value = ''
  resetForm()
  dialogVisible.value = true
}

function openEdit(row: Translation) {
  isEdit.value = true
  editingId.value = row.id
  resetForm()
  form.source_text = row.source_text
  form.translated_text = row.translated_text || ''
  form.enabled = row.enabled
  form.target_language = row.target_language
  dialogVisible.value = true
}

async function save() {
  await formRef.value.validate()
  saving.value = true
  try {
    const translatedText = form.translated_text.trim() || null
    if (isEdit.value) {
      await updateTranslation(editingId.value, {
        translated_text: translatedText,
        enabled: form.enabled
      })
    } else {
      const payload: TranslationPayload = {
        source_text: form.source_text.trim(),
        translated_text: translatedText,
        enabled: form.enabled,
        target_language: form.target_language
      }
      await createTranslation(payload)
    }
    ElMessage.success(t('common.save'))
    dialogVisible.value = false
    tableRef.value?.reload()
    await loadOverview()
  } catch {
    // 统一请求拦截器已提示错误。
  } finally {
    saving.value = false
  }
}

async function toggleEnabled(row: Translation, value: boolean) {
  row._switching = true
  try {
    await updateTranslation(row.id, {
      translated_text: row.translated_text || null,
      enabled: value
    })
    ElMessage.success(t('common.save'))
    await loadOverview()
  } catch {
    row.enabled = !value
  } finally {
    row._switching = false
  }
}

async function translateOne(row: Translation) {
  translatingId.value = row.id
  try {
    await translateTranslation(row.id, Math.max(30, overview.value.timeout_seconds + 5))
    ElMessage.success(t('translation.translationComplete'))
    tableRef.value?.reload()
    await loadOverview()
  } catch {
    // 统一请求拦截器已提示错误。
  } finally {
    translatingId.value = ''
  }
}

async function translatePending() {
  batchLoading.value = true
  try {
    const result = await translatePendingTranslations(20)
    ElMessage.success(t('translation.batchResult', result))
    tableRef.value?.reload()
    await loadOverview()
  } catch {
    // 统一请求拦截器已提示错误。
  } finally {
    batchLoading.value = false
  }
}

async function refreshCache() {
  cacheLoading.value = true
  try {
    await refreshTranslationCache()
    ElMessage.success(t('translation.cacheRefreshed'))
    await loadOverview()
  } catch {
    // 统一请求拦截器已提示错误。
  } finally {
    cacheLoading.value = false
  }
}

async function remove(row: Translation) {
  try {
    await ElMessageBox.confirm(t('translation.deleteConfirm', { source: row.source_text }), t('common.confirm'), {
      confirmButtonText: t('common.delete'),
      cancelButtonText: t('common.cancel'),
      type: 'warning'
    })
    await deleteTranslation(row.id)
    ElMessage.success(t('common.delete'))
    tableRef.value?.reload()
    await loadOverview()
  } catch {
    // 取消确认或请求失败均由对应组件处理。
  }
}

onMounted(() => {
  void loadOverview()
})
</script>

<style scoped>
.translation-description {
  margin: 0 0 16px;
}

.stats-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 12px;
  margin-bottom: 16px;
}

.stat-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px 16px;
  border: 1px solid var(--border-color);
  border-radius: 10px;
  background: var(--bg-surface);
}

.stat-label {
  color: var(--text-secondary);
  font-size: 12px;
}

.stat-value {
  color: var(--text-primary);
  font-size: 24px;
  line-height: 1;
}

.stat-failed .stat-value { color: var(--el-color-danger); }
.stat-pending .stat-value { color: var(--el-color-warning); }
.stat-translated .stat-value { color: var(--el-color-success); }

.provider-panel {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
  padding: 12px 16px;
  border: 1px solid var(--border-color);
  border-radius: 10px;
  background: var(--bg-subtle);
}

.provider-title,
.provider-details {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 14px;
}

.provider-title {
  font-weight: 600;
}

.provider-details {
  color: var(--text-secondary);
  font-size: 12px;
}

.translation-search {
  width: 240px;
}

.filter-select {
  width: 150px;
}

.source-text,
.translated-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.error-hint {
  display: block;
  max-width: 140px;
  margin-top: 4px;
  overflow: hidden;
  color: var(--el-color-danger);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.muted {
  color: var(--text-secondary);
}

.form-tip {
  margin-top: 6px;
  color: var(--text-secondary);
  font-size: 12px;
  line-height: 1.5;
}

@media (max-width: 1200px) {
  .stats-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .provider-panel {
    align-items: flex-start;
    flex-direction: column;
  }
}
</style>
