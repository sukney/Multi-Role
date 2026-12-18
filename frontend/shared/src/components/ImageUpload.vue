<template>
  <section v-permission="permission" class="image-upload">
    <div class="image-card">
      <div class="image-preview" :class="{ 'is-empty': !previewUrl, 'is-failed': !!error && !previewUrl }">
        <img v-if="previewUrl" :src="previewUrl" :alt="alt" />
        <div v-else class="image-placeholder">
          <span class="placeholder-plus">+</span>
          <span class="placeholder-text">{{ t('image.empty') }}</span>
        </div>
        <div v-if="uploading" class="image-overlay">
          <el-progress type="circle" :percentage="progress" :width="66" :stroke-width="4" />
        </div>
      </div>

      <div class="image-side">
        <div class="image-actions">
          <el-button type="primary" size="small" :disabled="disabled || uploading" @click="pick">
            {{ hasImage ? t('image.change') : t('image.select') }}
          </el-button>
          <el-button
            v-if="hasImage"
            link
            type="danger"
            size="small"
            :disabled="disabled || uploading"
            @click="clear"
          >
            {{ t('image.remove') }}
          </el-button>
        </div>
        <div class="image-meta">{{ metaText }}</div>
        <div v-if="error" class="image-error">
          <span class="image-error-text">{{ error }}</span>
          <el-button v-if="lastFile" link type="primary" size="small" :disabled="uploading" @click="retry">
            {{ t('image.retry') }}
          </el-button>
        </div>
      </div>
    </div>

    <input ref="inputRef" type="file" class="file-input" :accept="ACCEPT" @change="onSelect" />

    <el-dialog
      v-model="cropVisible"
      :title="t('image.cropTitle')"
      width="620px"
      append-to-body
      destroy-on-close
      :close-on-click-modal="false"
    >
      <div class="crop-body">
        <div class="crop-tip">{{ t('image.cropHint') }}</div>
        <div v-if="ratioChoices.length" class="crop-ratios">
          <el-radio-group v-model="activeRatio" size="small">
            <el-radio-button v-for="item in ratioChoices" :key="item.value" :value="item.value">
              {{ item.label }}
            </el-radio-button>
          </el-radio-group>
        </div>
        <div class="crop-stage">
          <VCropper
            v-if="cropVisible && cropSource"
            :key="`crop-${activeRatio}`"
            ref="cropperRef"
            :img="cropSource"
            :aspect-ratio="activeRatio"
            :width="560"
            :height="380"
          />
        </div>
      </div>
      <template #footer>
        <el-button @click="cropVisible = false">{{ t('image.cancelCrop') }}</el-button>
        <el-button type="primary" :loading="cropping" @click="confirmCrop">
          {{ t('image.confirmCrop') }}
        </el-button>
      </template>
    </el-dialog>
  </section>
</template>

<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { VCropper } from '../packages/effects/common-ui/src/components/cropper'
import { t } from '../i18n'
import type { FileItem } from '../types/storage'
import { formatFileSize, uploadFile } from '../utils/upload'
import type { FileStorageApi } from '../utils/upload'

/** VCropper 通过 defineExpose 暴露的方法，SFC 不带类型推导，这里显式声明。 */
interface CropperExpose {
  getCropImage(
    format?: 'image/jpeg' | 'image/png',
    quality?: number,
    outputType?: 'base64' | 'blob',
    targetWidth?: number,
    targetHeight?: number,
  ): Promise<Blob | string | undefined>
}

const props = withDefaults(defineProps<{
  api: FileStorageApi
  permission: string
  /** 已上传图片的文件 ID，配合 v-model 使用 */
  modelValue?: string
  /** 固定裁剪比例，如 '1:1'、'16:9'；留空则允许在裁剪弹窗里切换 */
  aspectRatio?: string
  /** 未固定比例时可选的裁剪比例 */
  ratioOptions?: string[]
  /** 单张图片大小上限（MiB），应与后端"单文件大小上限"一致 */
  maxSize?: number
  /** 裁剪输出宽度（px），0 表示按裁剪原始像素输出（上限 2048） */
  outputWidth?: number
  /** 输出格式：照片用 jpeg，需要透明通道用 png */
  format?: 'image/jpeg' | 'image/png'
  /** 输出质量（0-1），仅 jpeg 生效 */
  quality?: number
  disabled?: boolean
  /** 预览图 alt 文本 */
  alt?: string
  /** 操作区提示文案，留空用默认文案 */
  hint?: string
}>(), {
  modelValue: '',
  aspectRatio: '',
  ratioOptions: () => ['1:1', '4:3', '16:9', '3:4'],
  maxSize: 20,
  outputWidth: 0,
  format: 'image/jpeg',
  quality: 0.92,
  disabled: false,
  alt: 'image',
  hint: '',
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
  uploaded: [file: FileItem]
  removed: [fileId: string]
  changed: []
}>()

/** 只接受位图：GIF 裁剪后只剩首帧，SVG 栅格化语义也不一致，都不在范围内。 */
const ACCEPTED_MIME = new Set(['image/jpeg', 'image/png', 'image/webp', 'image/bmp'])
const ACCEPT = 'image/jpeg,image/png,image/webp,image/bmp'
const MAX_OUTPUT_WIDTH = 2048

const inputRef = ref<HTMLInputElement>()
const cropperRef = ref<CropperExpose>()

const cropVisible = ref(false)
const cropSource = ref('')
const cropMime = ref('image/jpeg')
const cropperName = ref('image')
const activeRatio = ref(props.aspectRatio)
const cropping = ref(false)

const uploading = ref(false)
const progress = ref(0)
const error = ref('')
const previewUrl = ref('')
const uploadedItem = ref<FileItem | null>(null)
const lastFile = ref<File | null>(null)
const sessionId = ref<string>()
let controller: AbortController | undefined
let sourceUrl = ''

const hasImage = computed(() => !!previewUrl.value)

const ratioChoices = computed(() => {
  if (props.aspectRatio) return []
  return [
    { value: '', label: t('image.ratioFree') },
    ...props.ratioOptions.map((value) => ({ value, label: value })),
  ]
})

const metaText = computed(() => {
  if (uploading.value) return t('image.uploading', { progress: progress.value })
  if (uploadedItem.value) {
    return `${uploadedItem.value.name} · ${formatFileSize(uploadedItem.value.size)}`
  }
  if (props.modelValue) return t('image.existing')
  return props.hint || t('image.hint', { size: props.maxSize })
})

function pick() {
  if (props.disabled || uploading.value) return
  inputRef.value?.click()
}

function onSelect(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return

  const mime = (file.type.split(';')[0] ?? '').trim().toLowerCase()
  if (!file.size || !ACCEPTED_MIME.has(mime)) {
    ElMessage.error(t('image.invalidImage'))
    return
  }
  if (file.size > props.maxSize * 1024 * 1024) {
    ElMessage.error(t('image.tooLarge', { size: `${props.maxSize} MiB` }))
    return
  }
  openCrop(file, mime)
}

function openCrop(file: File, mime: string) {
  releaseSource()
  sourceUrl = URL.createObjectURL(file)
  cropSource.value = sourceUrl
  cropperName.value = file.name
  cropMime.value = mime
  activeRatio.value = props.aspectRatio || ''
  cropVisible.value = true
}

async function confirmCrop() {
  if (!cropperRef.value || cropping.value) return
  cropping.value = true
  try {
    const format = outputFormat()
    const target = targetSize()
    const result = await cropperRef.value.getCropImage(format, props.quality, 'blob', target.width, target.height)
    if (!result || typeof result === 'string') throw new Error(t('image.cropFailed'))
    const file = new File([result], outputName(), { type: format })
    lastFile.value = file
    cropVisible.value = false
    showLocalPreview(result)
    await doUpload(file)
  } catch (e) {
    error.value = e instanceof Error ? e.message : t('image.cropFailed')
  } finally {
    cropping.value = false
  }
}

/** 缩放输出尺寸：只有在比例固定时才能同时算出宽高，否则单传宽度会把画面拉变形，干脆按原始裁剪像素输出。 */
function targetSize(): { width?: number; height?: number } {
  if (props.outputWidth <= 0) return {}
  const ratio = activeRatio.value || props.aspectRatio
  const match = /^([1-9]\d*):([1-9]\d*)$/.exec(ratio)
  if (!match) return {}
  const width = Math.min(props.outputWidth, MAX_OUTPUT_WIDTH)
  const ratioWidth = Number(match[1])
  const ratioHeight = Number(match[2])
  return { width, height: Math.max(1, Math.round((width * ratioHeight) / ratioWidth)) }
}

/** PNG 原图裁剪后仍出 PNG，其余统一转 JPEG，避免透明通道被压成黑底。 */
function outputFormat(): 'image/jpeg' | 'image/png' {
  return cropMime.value === 'image/png' ? 'image/png' : props.format
}

function outputName(): string {
  const base = cropperName.value.replace(/\.[^.]+$/, '').slice(0, 80) || 'image'
  const ext = outputFormat() === 'image/png' ? 'png' : 'jpg'
  return `${base}-${Date.now()}.${ext}`
}

function showLocalPreview(blob: Blob) {
  if (previewUrl.value.startsWith('blob:')) URL.revokeObjectURL(previewUrl.value)
  previewUrl.value = URL.createObjectURL(blob)
}

async function doUpload(file: File) {
  uploading.value = true
  progress.value = 0
  error.value = ''
  controller = new AbortController()
  try {
    const item = await uploadFile(props.api, file, {
      signal: controller.signal,
      onProgress: (value) => {
        progress.value = value
      },
      onSession: (session) => {
        sessionId.value = session.file.id
      },
    })
    uploadedItem.value = item
    sessionId.value = undefined
    progress.value = 100
    emit('update:modelValue', item.id)
    emit('uploaded', item)
    emit('changed')
  } catch (e) {
    const aborted = controller?.signal.aborted ?? false
    error.value = e instanceof Error ? e.message : t('image.uploadFailed')
    if (aborted && sessionId.value) {
      await props.api.cancelUpload(sessionId.value).catch(() => undefined)
      sessionId.value = undefined
    }
  } finally {
    controller = undefined
    uploading.value = false
  }
}

async function retry() {
  if (!lastFile.value || uploading.value) return
  await doUpload(lastFile.value)
}

function clear() {
  if (uploading.value) {
    controller?.abort()
    uploading.value = false
  }
  const previous = props.modelValue
  uploadedItem.value = null
  lastFile.value = null
  error.value = ''
  progress.value = 0
  if (previewUrl.value.startsWith('blob:')) URL.revokeObjectURL(previewUrl.value)
  previewUrl.value = ''
  if (previous) {
    emit('removed', previous)
    emit('update:modelValue', '')
  }
  emit('changed')
}

function releaseSource() {
  if (sourceUrl) {
    URL.revokeObjectURL(sourceUrl)
    sourceUrl = ''
  }
  cropSource.value = ''
}

watch(cropVisible, (visible) => {
  if (!visible) releaseSource()
})

/** 外部传入文件 ID 时用临时签名地址回显；刚上传的文件直接复用本地预览，避免多打一次下载接口。 */
watch(
  () => props.modelValue,
  async (value) => {
    if (!value) {
      if (!uploading.value) {
        if (previewUrl.value.startsWith('blob:')) URL.revokeObjectURL(previewUrl.value)
        previewUrl.value = ''
        uploadedItem.value = null
      }
      return
    }
    if (value === uploadedItem.value?.id) return
    try {
      const signed = await props.api.download(value, true)
      if (previewUrl.value.startsWith('blob:')) URL.revokeObjectURL(previewUrl.value)
      previewUrl.value = signed.url
    } catch {
      error.value = t('image.previewFailed')
    }
  },
  { immediate: true },
)

onUnmounted(() => {
  controller?.abort()
  releaseSource()
  if (previewUrl.value.startsWith('blob:')) URL.revokeObjectURL(previewUrl.value)
})

defineExpose({ clear })
</script>

<style scoped>
.image-upload { margin-bottom: 18px; }
.image-card { display: flex; align-items: flex-start; gap: 16px; padding: 16px; border: 1px solid var(--el-border-color); border-radius: 10px; background: var(--el-fill-color-blank); }
.image-preview { position: relative; display: flex; width: 148px; height: 148px; flex-shrink: 0; align-items: center; justify-content: center; overflow: hidden; border: 1px dashed var(--el-border-color); border-radius: 10px; background: var(--el-fill-color-light); }
.image-preview.is-failed { border-color: var(--el-color-danger); }
.image-preview img { width: 100%; height: 100%; object-fit: cover; }
.image-placeholder { display: flex; flex-direction: column; align-items: center; gap: 6px; color: var(--el-text-color-secondary); }
.placeholder-plus { font-size: 26px; font-weight: 600; line-height: 1; }
.placeholder-text { font-size: 12px; }
.image-overlay { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: rgb(0 0 0 / 45%); }
.image-side { display: flex; min-width: 0; flex: 1; flex-direction: column; gap: 10px; }
.image-actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.image-meta { color: var(--el-text-color-secondary); font-size: 12px; line-height: 1.6; }
.image-error { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; color: var(--el-color-danger); font-size: 12px; }
.file-input { display: none; }
.crop-body { display: flex; flex-direction: column; gap: 12px; }
.crop-tip { color: var(--el-text-color-secondary); font-size: 12px; }
.crop-ratios { display: flex; flex-wrap: wrap; }
.crop-stage { display: flex; min-height: 380px; align-items: center; justify-content: center; border-radius: 8px; background: var(--el-fill-color-light); }
@media (max-width: 768px) {
  .image-card { flex-direction: column; }
  .image-preview { width: 100%; height: 180px; }
}
</style>
