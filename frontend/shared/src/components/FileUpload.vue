<template>
  <section v-permission="permission" class="file-upload">
    <div class="upload-toolbar">
      <input ref="inputRef" type="file" :multiple="multiple" class="file-input" @change="selectFiles" />
      <el-button type="primary" :disabled="disabled" :loading="active" @click="inputRef?.click()">
        {{ t('file.selectFiles') }}
      </el-button>
      <span class="upload-hint">{{ t('file.uploadHint') }}</span>
    </div>

    <div v-if="tasks.length" class="upload-list">
      <div v-for="task in tasks" :key="task.key" class="upload-item">
        <div class="upload-meta">
          <div class="file-name" :title="task.file.name">{{ task.file.name }}</div>
          <div class="file-subline">
            <span>{{ formatFileSize(task.file.size) }}</span>
            <span>{{ statusLabel(task.status) }}</span>
            <span v-if="task.status === 'uploading' || task.status === 'hashing'">{{ task.progress }}%</span>
          </div>
        </div>
        <el-progress
          v-if="!['completed', 'failed', 'cancelled'].includes(task.status)"
          :percentage="task.progress"
          :stroke-width="8"
          class="upload-progress"
        />
        <div v-if="task.error" class="upload-error">{{ task.error }}</div>
        <div class="upload-actions">
          <el-button
            v-if="['failed', 'cancelled'].includes(task.status)"
            link
            type="primary"
            :disabled="disabled || active"
            @click="retry(task)"
          >
            {{ t('file.retry') }}
          </el-button>
          <el-button
            v-if="['waiting', 'hashing', 'uploading'].includes(task.status)"
            link
            type="danger"
            @click="cancel(task)"
          >
            {{ t('file.cancel') }}
          </el-button>
          <el-button
            v-if="['completed', 'failed', 'cancelled'].includes(task.status)"
            link
            :disabled="active"
            @click="remove(task)"
          >
            {{ t('file.remove') }}
          </el-button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { ElMessage } from 'element-plus'
import { t } from '../i18n'
import type { CreateUploadResponse, FileItem } from '../types/storage'
import { formatFileSize, uploadFile, resumeUpload } from '../utils/upload'
import type { FileStorageApi } from '../utils/upload'

const props = withDefaults(defineProps<{
  api: FileStorageApi
  permission: string
  multiple?: boolean
  disabled?: boolean
}>(), { multiple: true, disabled: false })

const emit = defineEmits<{
  uploaded: [file: FileItem]
  changed: []
}>()

type TaskStatus = 'waiting' | 'hashing' | 'uploading' | 'completed' | 'failed' | 'cancelled'
interface UploadTask {
  key: string
  file: File
  status: TaskStatus
  progress: number
  error: string
  sessionId?: string
  sessionMode?: 'single' | 'multipart'
  controller?: AbortController
}

const supportedMime = new Set([
  'image/jpeg', 'image/png', 'image/gif', 'image/webp', 'image/svg+xml', 'image/bmp',
  'application/pdf', 'text/plain', 'text/csv', 'text/markdown', 'application/json', 'application/xml',
  'application/zip', 'application/x-zip-compressed', 'application/x-rar-compressed', 'application/x-7z-compressed',
  'application/msword', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  'application/vnd.ms-excel', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  'application/vnd.ms-powerpoint', 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  'audio/mpeg', 'audio/mp4', 'audio/wav', 'audio/ogg', 'video/mp4', 'video/webm', 'video/quicktime',
])

const inputRef = ref<HTMLInputElement>()
const tasks = ref<UploadTask[]>([])
const active = ref(false)
let sequence = 0

function statusLabel(status: TaskStatus): string {
  const labels: Record<TaskStatus, string> = {
    waiting: t('file.statusWaiting'),
    hashing: t('file.statusHashing'),
    uploading: t('file.statusUploading'),
    completed: t('file.statusCompleted'),
    failed: t('file.statusFailed'),
    cancelled: t('file.statusCancelled'),
  }
  return labels[status]
}

function selectFiles(event: Event) {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files || [])
  input.value = ''
  for (const file of files) {
    const mime = (file.type.split(';')[0] ?? '').trim().toLowerCase()
    if (!file.size || !supportedMime.has(mime)) {
      ElMessage.error(t('file.invalidFile', { name: file.name }))
      continue
    }
    tasks.value.push({
      key: `${Date.now()}-${sequence++}`,
      file,
      status: 'waiting',
      progress: 0,
      error: '',
    })
  }
  void processQueue()
}

async function processQueue() {
  if (active.value) return
  active.value = true
  try {
    for (const task of tasks.value) {
      if (task.status === 'waiting') await runTask(task, 'new')
    }
  } finally {
    active.value = false
  }
}

async function runTask(task: UploadTask, mode: 'new' | 'resume' | 'restart') {
  task.error = ''
  task.progress = 0
  task.controller = new AbortController()
  task.status = mode === 'resume' ? 'uploading' : 'hashing'
  try {
    if (mode === 'resume' && task.sessionId) {
      const result = await resumeUpload(props.api, task.sessionId, task.file, optionsFor(task))
      finishTask(task, result)
      return
    }
    if (mode === 'restart' && task.sessionId) {
      await props.api.cancelUpload(task.sessionId).catch(() => undefined)
      task.sessionId = undefined
      task.sessionMode = undefined
    }
    const result = await uploadFile(props.api, task.file, optionsFor(task))
    finishTask(task, result)
  } catch (error) {
    const aborted = task.controller.signal.aborted
    task.status = aborted ? 'cancelled' : 'failed'
    task.error = error instanceof Error ? error.message : t('file.uploadFailed')
    if (aborted && task.sessionId) {
      await props.api.cancelUpload(task.sessionId).catch(() => undefined)
      task.sessionId = undefined
      task.sessionMode = undefined
    }
  } finally {
    task.controller = undefined
    emit('changed')
  }
}

function optionsFor(task: UploadTask) {
  return {
    signal: task.controller?.signal,
    onProgress: (progress: number) => {
      task.progress = progress
      if (progress >= 10) task.status = 'uploading'
    },
    onSession: (session: CreateUploadResponse) => {
      task.sessionId = session.file.id
      task.sessionMode = session.mode
    },
  }
}

function finishTask(task: UploadTask, file: FileItem) {
  task.status = 'completed'
  task.progress = 100
  task.sessionId = undefined
  task.sessionMode = undefined
  emit('uploaded', file)
}

async function retry(task: UploadTask) {
  if (active.value) return
  active.value = true
  try {
    await runTask(task, task.sessionId ? 'resume' : 'restart')
  } finally {
    active.value = false
  }
}

async function cancel(task: UploadTask) {
  task.controller?.abort()
  if (task.sessionId) await props.api.cancelUpload(task.sessionId).catch(() => undefined)
  task.status = 'cancelled'
  task.sessionId = undefined
  task.sessionMode = undefined
  emit('changed')
}

async function remove(task: UploadTask) {
  if (!['completed', 'failed', 'cancelled'].includes(task.status)) return
  if (task.sessionId && task.status !== 'completed') {
    await props.api.cancelUpload(task.sessionId).catch(() => undefined)
  }
  tasks.value = tasks.value.filter((item) => item.key !== task.key)
  emit('changed')
}
</script>

<style scoped>
.file-upload { margin-bottom: 18px; padding: 16px; border: 1px solid var(--el-border-color); border-radius: 10px; background: var(--el-fill-color-blank); }
.upload-toolbar { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
.file-input { display: none; }
.upload-hint { color: var(--el-text-color-secondary); font-size: 12px; }
.upload-list { display: grid; gap: 10px; margin-top: 14px; }
.upload-item { display: grid; grid-template-columns: minmax(180px, 1fr) minmax(160px, 320px) auto; align-items: center; gap: 14px; padding: 12px; border-radius: 8px; background: var(--el-fill-color-light); }
.upload-meta { min-width: 0; }
.file-name { overflow: hidden; color: var(--el-text-color-primary); font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.file-subline { display: flex; gap: 12px; margin-top: 5px; color: var(--el-text-color-secondary); font-size: 12px; }
.upload-progress { width: 100%; }
.upload-error { grid-column: 1 / -1; color: var(--el-color-danger); font-size: 12px; }
.upload-actions { display: flex; justify-content: flex-end; flex-wrap: wrap; }
@media (max-width: 768px) {
  .upload-item { grid-template-columns: 1fr; gap: 8px; }
  .upload-actions { justify-content: flex-start; }
}
</style>
