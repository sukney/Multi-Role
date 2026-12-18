<template>
  <div class="shared-select">
    <div v-if="initLoading" class="shared-select__loading">
      <el-icon class="is-loading"><Loading /></el-icon>
    </div>

    <el-select
      ref="selectRef"
      v-model="modelValue"
      v-bind="$attrs"
      :loading="loading"
      @change="change"
      @visible-change="visibleChange"
    >
      <template v-if="$slots.header" #header>
        <slot name="header" :options="options" :loading="loading" :reload="reload" />
      </template>

      <el-option
        v-for="item in options"
        :key="item[fieldProps.value]"
        :label="item[fieldProps.label]"
        :value="item[fieldProps.value]"
        :disabled="item[fieldProps.disabled]"
      >
        <slot name="option" :data="item">{{ item[fieldProps.label] }}</slot>
      </el-option>

      <template v-if="$slots.footer" #footer>
        <slot name="footer" :options="options" :loading="loading" :reload="reload" />
      </template>
    </el-select>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { Loading } from '@element-plus/icons-vue'

type SelectOption = Record<string, any>
type SelectLoader = (params: Record<string, any>) => any

interface OptionProps {
  label?: string
  value?: string
  disabled?: string
}

interface Props {
  /** 本地选项；非空时优先于远程取数 */
  data?: SelectOption[]
  /** 取数函数，接收 params；dic 非空时额外传入 type_code */
  fetch?: SelectLoader
  /** 兼容参考实现的 get(params) 接口 */
  apiObj?: { get: SelectLoader }
  /** 字典编码，仅用于远程查询参数 */
  dic?: string
  params?: Record<string, any>
  /** 自定义 label/value/disabled 对应字段 */
  props?: OptionProps
}

const modelValue = defineModel<any>()
const props = withDefaults(defineProps<Props>(), {
  data: () => [],
  dic: '',
  params: () => ({}),
  props: () => ({})
})

const emit = defineEmits<{
  change: [value: any]
  'visible-change': [visible: boolean]
  /** 单选返回行对象，多选返回行对象数组 */
  itemchange: [value: any, items: SelectOption | SelectOption[] | undefined]
  dataChange: [options: SelectOption[]]
  error: [error: unknown]
}>()

defineOptions({ inheritAttrs: false })

const selectRef = ref<any>()
const options = ref<SelectOption[]>([])
const loading = ref(false)
const initLoading = ref(false)
let requestSequence = 0
const loadedOnce = ref(false)

const fieldProps = computed(() => ({
  label: 'label',
  value: 'value',
  disabled: 'disabled',
  ...props.props
}))

const hasLocalData = computed(() => props.data.length > 0)
const remoteLoader = computed<SelectLoader | undefined>(() => props.fetch || props.apiObj?.get)
const paramsSignature = computed(() => JSON.stringify(props.params))

initLoading.value = !hasLocalData.value && Boolean(remoteLoader.value)

function normalizeOptions(result: any): SelectOption[] {
  if (Array.isArray(result)) return result
  if (!result || typeof result !== 'object') return []
  if (Array.isArray(result.items)) return result.items
  if (Array.isArray(result.rows)) return result.rows
  if (Array.isArray(result.data)) return result.data
  if (Array.isArray(result.data?.items)) return result.data.items
  if (Array.isArray(result.data?.rows)) return result.data.rows
  return []
}

function applyLocalData() {
  if (!hasLocalData.value) return
  requestSequence += 1
  options.value = [...props.data]
  loading.value = false
  initLoading.value = false
}

async function reload() {
  if (hasLocalData.value) {
    applyLocalData()
    return
  }

  const loader = remoteLoader.value
  if (!loader) {
    requestSequence += 1
    options.value = []
    loading.value = false
    initLoading.value = false
    return
  }

  const sequence = ++requestSequence
  const query = {
    ...(props.dic ? { type_code: props.dic } : {}),
    ...props.params
  }
  loading.value = true
  if (!loadedOnce.value) initLoading.value = true

  try {
    const result = props.fetch ? await props.fetch(query) : await props.apiObj!.get(query)
    if (sequence !== requestSequence) return
    options.value = normalizeOptions(result)
    loadedOnce.value = true
    emit('dataChange', options.value)
  } catch (error) {
    if (sequence !== requestSequence) return
    emit('error', error)
  } finally {
    if (sequence === requestSequence) {
      loading.value = false
      initLoading.value = false
    }
  }
}

function change(value: any) {
  const keys = fieldProps.value
  const items = Array.isArray(value)
    ? options.value.filter((item) => value.includes(item[keys.value]))
    : options.value.find((item) => item[keys.value] === value)

  emit('change', value)
  emit('itemchange', value, items)
}

function visibleChange(visible: boolean) {
  emit('visible-change', visible)
  if (visible && !hasLocalData.value) void reload()
}

watch(() => props.data, () => {
  if (hasLocalData.value) applyLocalData()
  else void reload()
}, { deep: true, immediate: true })
watch(paramsSignature, () => {
  if (!hasLocalData.value) void reload()
})
watch(() => props.dic, () => {
  if (!hasLocalData.value) void reload()
})

onBeforeUnmount(() => {
  requestSequence += 1
})

defineExpose({
  reload,
  getRemoteData: reload,
  getOptions: () => options.value,
  focus: () => selectRef.value?.focus(),
  blur: () => selectRef.value?.blur()
})
</script>

<style scoped>
.shared-select {
  position: relative;
  display: inline-block;
  width: 100%;
}

.shared-select :deep(.el-select) {
  width: 100%;
}

.shared-select__loading {
  position: absolute;
  z-index: 100;
  inset: 0;
  display: flex;
  align-items: center;
  padding-left: 10px;
  border: 1px solid var(--el-border-color-light);
  border-radius: var(--el-border-radius-base);
  background: var(--el-bg-color);
}

.shared-select__loading .el-icon {
  font-size: 14px;
}
</style>
