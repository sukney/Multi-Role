<template>
  <div class="file-manager">
    <el-card shadow="never" class="manager-card">
      <template #header>
        <div class="manager-heading">
          <div>
            <h2>{{ t('file.title') }}</h2>
            <p>{{ t('file.description') }}</p>
          </div>
          <el-button :loading="loading" @click="loadFiles">{{ t('file.refresh') }}</el-button>
        </div>
      </template>

      <FileUpload :api="api" permission="file:upload" :disabled="false" @uploaded="loadFiles" @changed="loadFiles" />

      <div class="filters">
        <el-input
          v-model="filters.keyword"
          :placeholder="t('file.searchPlaceholder')"
          clearable
          class="filter-keyword"
          @keyup.enter="search"
          @clear="search"
        />
        <el-select v-model="filters.provider" clearable :placeholder="t('file.allProviders')" class="filter-control" @change="search">
          <el-option v-for="provider in providerOptions" :key="provider.value" :label="provider.label" :value="provider.value" />
        </el-select>
        <el-select v-model="filters.mime" clearable :placeholder="t('file.allMimes')" class="filter-control" @change="search">
          <el-option v-for="mime in mimeOptions" :key="mime.value" :label="mime.label" :value="mime.value" />
        </el-select>
        <el-select v-model="filters.status" clearable :placeholder="t('file.allStatuses')" class="filter-control" @change="search">
          <el-option v-for="status in statusOptions" :key="status.value" :label="status.label" :value="status.value" />
        </el-select>
        <el-button type="primary" @click="search">{{ t('common.search') }}</el-button>
      </div>

      <div class="table-scroll">
        <el-table v-loading="loading" :data="files" row-key="id" size="small" class="file-table">
          <el-table-column prop="name" :label="t('file.name')" min-width="220" show-overflow-tooltip>
            <template #default="{ row }">
              <div class="name-cell">
                <span class="file-badge">{{ fileTypeLabel(row.mime) }}</span>
                <div>
                  <div class="file-title">{{ row.name }}</div>
                  <div class="file-id">ID {{ row.id }}</div>
                </div>
              </div>
            </template>
          </el-table-column>
          <el-table-column prop="size" :label="t('file.size')" min-width="100">
            <template #default="{ row }">{{ formatFileSize(row.size) }}</template>
          </el-table-column>
          <el-table-column prop="mime" :label="t('file.mime')" min-width="170" show-overflow-tooltip />
          <el-table-column prop="provider" :label="t('file.provider')" min-width="100">
            <template #default="{ row }">{{ providerLabel(row.provider) }}</template>
          </el-table-column>
          <el-table-column prop="status" :label="t('file.status')" min-width="100">
            <template #default="{ row }">
              <el-tag :type="statusTagType(row.status)" size="small">{{ statusLabel(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column prop="createdAt" :label="t('file.createdAt')" min-width="170">
            <template #default="{ row }">{{ formatDate(row.createdAt) }}</template>
          </el-table-column>
          <el-table-column :label="t('common.actions')" min-width="260" fixed="right">
            <template #default="{ row }">
              <div class="row-actions">
                <template v-if="row.status === 'completed'">
                  <el-button v-permission="'file:read'" link type="primary" @click="previewOrDownload(row)">
                    {{ isPreviewable(row.mime) ? t('file.preview') : t('file.download') }}
                  </el-button>
                  <el-button v-permission="'file:read'" link type="primary" @click="copyLink(row)">{{ t('file.copyLink') }}</el-button>
                  <el-button v-permission="'file:upload'" link type="primary" @click="rename(row)">{{ t('file.rename') }}</el-button>
                </template>
                <template v-else>
                  <el-button
                    v-if="canResume(row)"
                    v-permission="'file:upload'"
                    link
                    type="primary"
                    :disabled="Boolean(busyId)"
                    @click="openResume(row)"
                  >
                    {{ row.status === 'uploading' ? t('file.resume') : t('file.retry') }}
                  </el-button>
                  <el-button
                    v-if="row.status === 'uploading'"
                    v-permission="'file:upload'"
                    link
                    type="danger"
                    :disabled="Boolean(busyId)"
                    @click="cancelUpload(row)"
                  >
                    {{ t('file.cancel') }}
                  </el-button>
                </template>
                <el-button v-permission="'file:delete'" link type="danger" :disabled="Boolean(busyId)" @click="remove(row)">
                  {{ t('common.delete') }}
                </el-button>
              </div>
            </template>
          </el-table-column>
          <template #empty><div class="table-empty">{{ t('file.empty') }}</div></template>
        </el-table>
      </div>

      <div class="pagination">
        <el-pagination
          v-model:current-page="page"
          v-model:page-size="pageSize"
          :total="total"
          :page-sizes="[10, 20, 50, 100]"
          layout="prev, pager, next, sizes, total"
          background
          @current-change="loadFiles"
          @size-change="search"
        />
      </div>
    </el-card>

    <el-dialog v-model="previewVisible" :title="previewName" width="min(960px, 92vw)" destroy-on-close @closed="clearPreview">
      <div v-loading="previewLoading" class="preview-body">
        <img v-if="previewMime.startsWith('image/') && previewUrl" :src="previewUrl" :alt="previewName" />
        <iframe v-else-if="previewMime === 'application/pdf' && previewUrl" :src="previewUrl" :title="previewName" />
        <div v-else class="preview-placeholder">{{ t('file.previewUnavailable') }}</div>
      </div>
      <template #footer>
        <el-button @click="previewVisible = false">{{ t('actions.close') }}</el-button>
        <el-button v-if="previewUrl" type="primary" @click="downloadPreview">{{ t('file.download') }}</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="resumeVisible" :title="t('file.resumeTitle')" width="min(520px, 92vw)">
      <el-alert :title="t('file.resumeHint')" type="info" :closable="false" show-icon />
      <div class="resume-file">
        <div><strong>{{ resumeTarget?.name }}</strong></div>
        <span>{{ resumeTarget ? formatFileSize(resumeTarget.size) : '' }}</span>
      </div>
      <input ref="resumeInputRef" type="file" class="file-input" @change="selectResumeFile" />
      <el-button class="resume-select" @click="resumeInputRef?.click()">{{ t('file.chooseSameFile') }}</el-button>
      <span v-if="resumeFile" class="resume-selected">{{ resumeFile.name }}</span>
      <el-progress v-if="resumeProgress > 0" :percentage="resumeProgress" :stroke-width="8" />
      <template #footer>
        <el-button @click="resumeVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="resumeLoading" :disabled="!resumeFile" @click="confirmResume">{{ t('file.resume') }}</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { t } from '../i18n'
import FileUpload from './FileUpload.vue'
import type { FileItem } from '../types/storage'
import { formatFileSize, resumeUpload, uploadFile } from '../utils/upload'
import type { FileStorageApi } from '../utils/upload'

const props = defineProps<{
  api: FileStorageApi
  currentUserId?: string
}>()

const files = ref<FileItem[]>([])
const loading = ref(false)
const page = ref(1)
const pageSize = ref(20)
const total = ref(0)
const busyId = ref('')
const filters = reactive({ keyword: '', provider: '', mime: '', status: '' })
const providerOptions = [
  { value: 'minio', label: 'MinIO' },
  { value: 'oss', label: '阿里云 OSS' },
  { value: 'cos', label: '腾讯云 COS' },
]
const mimeOptions = [
  { value: 'image', label: t('file.mimeImage') },
  { value: 'application/pdf', label: 'PDF' },
  { value: 'text', label: t('file.mimeText') },
  { value: 'audio', label: t('file.mimeAudio') },
  { value: 'video', label: t('file.mimeVideo') },
  { value: 'application/zip', label: 'ZIP' },
  { value: 'application/vnd', label: t('file.mimeOffice') },
]
const statusOptions = [
  { value: 'uploading', label: t('file.statusUploading') },
  { value: 'completed', label: t('file.statusCompleted') },
  { value: 'failed', label: t('file.statusFailed') },
]

const previewVisible = ref(false)
const previewLoading = ref(false)
const previewUrl = ref('')
const previewName = ref('')
const previewMime = ref('')
const previewFile = ref<FileItem>()
const resumeVisible = ref(false)
const resumeLoading = ref(false)
const resumeProgress = ref(0)
const resumeTarget = ref<FileItem>()
const resumeFile = ref<File>()
const resumeInputRef = ref<HTMLInputElement>()

async function loadFiles() {
  loading.value = true
  try {
    const params: Record<string, unknown> = {
      page: page.value,
      pageSize: pageSize.value,
      keyword: filters.keyword.trim() || undefined,
      provider: filters.provider || undefined,
      mime: filters.mime || undefined,
      status: filters.status || undefined,
    }
    const result = await props.api.listFiles(params)
    files.value = result.items
    total.value = result.total
    if (page.value > 1 && !files.value.length && total.value > 0) {
      page.value = Math.max(1, Math.ceil(total.value / pageSize.value))
      await loadFiles()
    }
  } catch {
    // 请求拦截器已展示错误，避免刷新按钮和挂载钩子产生未处理拒绝。
  } finally {
    loading.value = false
  }
}

function search() {
  page.value = 1
  void loadFiles()
}

function providerLabel(value: string): string {
  return providerOptions.find((item) => item.value === value)?.label || value
}

function statusLabel(value: string): string {
  return statusOptions.find((item) => item.value === value)?.label || value
}

function statusTagType(value: string): 'success' | 'warning' | 'danger' | 'info' {
  if (value === 'completed') return 'success'
  if (value === 'uploading') return 'warning'
  if (value === 'failed') return 'danger'
  return 'info'
}

function fileTypeLabel(mime: string): string {
  if (mime.startsWith('image/')) return t('file.mimeImage')
  if (mime === 'application/pdf') return 'PDF'
  return mime.includes('sheet') || mime.includes('word') || mime.includes('presentation') ? t('file.mimeOffice') : t('file.mimeOther')
}

function isPreviewable(mime: string): boolean {
  return mime.startsWith('image/') || mime === 'application/pdf'
}

function formatDate(value: string): string {
  const normalized = value.includes('T') ? value : `${value.replace(' ', 'T')}Z`
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(normalized))
}

function canResume(row: FileItem): boolean {
  return Boolean(props.currentUserId) && row.uploaderId === props.currentUserId && ['uploading', 'failed'].includes(row.status)
}

async function previewOrDownload(row: FileItem) {
  if (isPreviewable(row.mime)) await preview(row)
  else await download(row)
}

async function preview(row: FileItem) {
  previewLoading.value = true
  previewVisible.value = true
  previewFile.value = row
  previewName.value = row.name
  previewMime.value = row.mime
  try {
    previewUrl.value = (await props.api.download(row.id, true)).url
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : t('file.previewFailed'))
  } finally {
    previewLoading.value = false
  }
}

function clearPreview() {
  previewUrl.value = ''
  previewFile.value = undefined
}

async function download(row?: FileItem) {
  const target = row || previewFile.value
  if (!target) return
  busyId.value = target.id
  try {
    const signed = await props.api.download(target.id)
    const anchor = document.createElement('a')
    anchor.href = signed.url
    anchor.download = target.name
    anchor.rel = 'noopener'
    document.body.appendChild(anchor)
    anchor.click()
    anchor.remove()
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : t('file.downloadFailed'))
  } finally {
    busyId.value = ''
  }
}

function downloadPreview() {
  void download()
}

async function copyLink(row: FileItem) {
  try {
    const signed = await props.api.download(row.id)
    await navigator.clipboard.writeText(signed.url)
    ElMessage.success(t('file.linkCopied'))
  } catch {
    ElMessage.error(t('file.copyFailed'))
  }
}

async function rename(row: FileItem) {
  try {
    const result = await ElMessageBox.prompt(t('file.renameHint'), t('file.rename'), {
      inputValue: row.name,
      confirmButtonText: t('common.save'),
      cancelButtonText: t('common.cancel'),
      inputValidator: (value) => Boolean(value?.trim()) || t('file.nameRequired'),
    })
    if (!result.value.trim()) return
    busyId.value = row.id
    await props.api.rename(row.id, result.value.trim())
    ElMessage.success(t('file.renameSuccess'))
    await loadFiles()
  } catch (error) {
    if (error !== 'cancel' && error !== 'close') {
      ElMessage.error(error instanceof Error ? error.message : t('file.actionFailed'))
    }
  } finally {
    busyId.value = ''
  }
}

async function remove(row: FileItem) {
  try {
    await ElMessageBox.confirm(t('file.deleteConfirm', { name: row.name }), t('file.delete'), {
      type: 'warning',
      confirmButtonText: t('common.delete'),
      cancelButtonText: t('common.cancel'),
    })
    busyId.value = row.id
    await props.api.deleteFile(row.id)
    ElMessage.success(t('file.deleteSuccess'))
    await loadFiles()
  } catch (error) {
    if (error !== 'cancel' && error !== 'close') {
      ElMessage.error(error instanceof Error ? error.message : t('file.actionFailed'))
    }
  } finally {
    busyId.value = ''
  }
}

async function cancelUpload(row: FileItem) {
  try {
    await ElMessageBox.confirm(t('file.cancelConfirm'), t('file.cancel'), { type: 'warning' })
    busyId.value = row.id
    await props.api.cancelUpload(row.id)
    ElMessage.success(t('file.cancelSuccess'))
    await loadFiles()
  } catch (error) {
    if (error !== 'cancel' && error !== 'close') {
      ElMessage.error(error instanceof Error ? error.message : t('file.actionFailed'))
    }
  } finally {
    busyId.value = ''
  }
}

function openResume(row: FileItem) {
  resumeTarget.value = row
  resumeFile.value = undefined
  resumeProgress.value = 0
  resumeVisible.value = true
}

function selectResumeFile(event: Event) {
  const input = event.target as HTMLInputElement
  resumeFile.value = input.files?.[0]
  input.value = ''
}

async function confirmResume() {
  const target = resumeTarget.value
  const file = resumeFile.value
  if (!target || !file) return
  resumeLoading.value = true
  resumeProgress.value = 0
  try {
    const options = { onProgress: (value: number) => { resumeProgress.value = value } }
    if (target.status === 'uploading') await resumeUpload(props.api, target.id, file, options)
    else {
      await props.api.cancelUpload(target.id).catch(() => undefined)
      await uploadFile(props.api, file, options)
    }
    ElMessage.success(t('file.resumeSuccess'))
    resumeVisible.value = false
    await loadFiles()
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : t('file.uploadFailed'))
  } finally {
    resumeLoading.value = false
  }
}

onMounted(loadFiles)
</script>

<style scoped>
.manager-card { border-radius: 12px; }
.manager-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.manager-heading h2 { margin: 0 0 6px; color: var(--text-primary); }
.manager-heading p { margin: 0; color: var(--text-secondary); font-size: 13px; }
.filters { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-bottom: 16px; }
.filter-keyword { width: 260px; }
.filter-control { width: 180px; }
.table-scroll { width: 100%; overflow-x: auto; }
.file-table { min-width: 1050px; }
.name-cell { display: flex; align-items: center; gap: 10px; }
.file-badge { display: inline-flex; align-items: center; justify-content: center; min-width: 42px; height: 32px; padding: 0 6px; border-radius: 6px; color: var(--el-color-primary); background: var(--el-color-primary-light-9); font-size: 10px; font-weight: 700; }
.file-title { color: var(--el-text-color-primary); font-weight: 600; }
.file-id { margin-top: 3px; color: var(--el-text-color-secondary); font-size: 11px; }
.row-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 2px 10px; }
.table-empty { padding: 36px 0; color: var(--el-text-color-secondary); }
.pagination { display: flex; justify-content: flex-end; margin-top: 18px; overflow-x: auto; }
.preview-body { display: flex; align-items: center; justify-content: center; min-height: 360px; max-height: 72vh; overflow: auto; }
.preview-body img { display: block; max-width: 100%; max-height: 68vh; object-fit: contain; }
.preview-body iframe { width: 100%; height: 68vh; border: 0; }
.preview-placeholder { color: var(--el-text-color-secondary); }
.resume-file { display: flex; justify-content: space-between; gap: 12px; margin: 18px 0 12px; color: var(--el-text-color-secondary); }
.file-input { display: none; }
.resume-select { margin-top: 18px; }
.resume-selected { margin-left: 12px; color: var(--el-text-color-primary); }
@media (max-width: 768px) {
  .manager-heading { align-items: flex-start; }
  .filter-keyword, .filter-control { width: 100%; }
  .pagination { justify-content: flex-start; }
  .preview-body { min-height: 240px; }
}
</style>
