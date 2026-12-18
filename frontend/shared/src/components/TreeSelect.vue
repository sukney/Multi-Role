<template>
  <div class="shared-tree-select">
    <el-tree-select
      ref="treeSelectRef"
      v-model="modelValue"
      v-bind="$attrs"
      :data="treeData"
      :loading="loading"
      :node-key="resolvedNodeKey"
      :props="treeProps"
      @change="change"
      @visible-change="visibleChange"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

type TreeNode = Record<string, any>
type TreeLoader = (params: Record<string, any>) => any

interface TreeOptionProps {
  label?: string
  children?: string
  value?: string
  disabled?: string
}

interface Props {
  /** 本地树数据；提供 fetch/apiObj 时仅作为加载期间的兜底 */
  data?: TreeNode[]
  /** 每次展开下拉时调用的取数函数 */
  fetch?: TreeLoader
  /** 兼容 get(params) 接口 */
  apiObj?: { get: TreeLoader }
  /** 字典编码，仅用于远程查询参数 */
  dic?: string
  params?: Record<string, any>
  /** 树字段映射 */
  props?: TreeOptionProps
  /** 节点主键，默认取 props.value，再退回 id */
  nodeKey?: string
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
  dataChange: [nodes: TreeNode[]]
  error: [error: unknown]
}>()

defineOptions({ inheritAttrs: false })

const treeSelectRef = ref<any>()
const treeData = ref<TreeNode[]>([])
const loading = ref(false)
const mounted = ref(false)
let requestSequence = 0

const treeProps = computed(() => ({
  label: 'label',
  children: 'children',
  value: 'value',
  disabled: 'disabled',
  ...props.props
}))
const resolvedNodeKey = computed(() => props.nodeKey || treeProps.value.value || 'id')
const remoteLoader = computed<TreeLoader | undefined>(() => props.fetch || props.apiObj?.get)
const paramsSignature = computed(() => JSON.stringify(props.params))

function normalizeTree(result: any): TreeNode[] {
  if (Array.isArray(result)) return result
  if (!result || typeof result !== 'object') return []
  if (Array.isArray(result.items)) return result.items
  if (Array.isArray(result.rows)) return result.rows
  if (Array.isArray(result.data)) return result.data
  if (Array.isArray(result.data?.items)) return result.data.items
  if (Array.isArray(result.data?.rows)) return result.data.rows
  return []
}

async function reload() {
  const loader = remoteLoader.value
  if (!loader) {
    requestSequence += 1
    treeData.value = [...props.data]
    loading.value = false
    return
  }

  const sequence = ++requestSequence
  const query = {
    ...(props.dic ? { type_code: props.dic } : {}),
    ...props.params
  }
  loading.value = true
  try {
    const result = props.fetch ? await props.fetch(query) : await props.apiObj!.get(query)
    if (sequence !== requestSequence) return
    treeData.value = normalizeTree(result)
    emit('dataChange', treeData.value)
  } catch (error) {
    if (sequence !== requestSequence) return
    // 保留已有树，避免一次请求失败把下拉清空。
    emit('error', error)
  } finally {
    if (sequence === requestSequence) loading.value = false
  }
}

function change(value: any) {
  emit('change', value)
}

/** 关键行为：每次下拉展开都重新取数，与 shared Select 保持一致。 */
function visibleChange(visible: boolean) {
  emit('visible-change', visible)
  if (visible && remoteLoader.value && mounted.value) void reload()
}

watch(() => props.data, (value) => {
  if (!remoteLoader.value) treeData.value = [...(value || [])]
}, { deep: true })

watch(paramsSignature, () => {
  if (mounted.value && remoteLoader.value) void reload()
})

watch(() => props.dic, () => {
  if (mounted.value && remoteLoader.value) void reload()
})

onMounted(() => {
  mounted.value = true
  if (remoteLoader.value) void reload()
  else treeData.value = [...props.data]
})

onBeforeUnmount(() => {
  requestSequence += 1
})

defineExpose({
  reload,
  getRemoteData: reload,
  getOptions: () => treeData.value,
  getNodeKey: () => resolvedNodeKey.value,
  focus: () => treeSelectRef.value?.focus(),
  blur: () => treeSelectRef.value?.blur()
})
</script>

<style scoped>
.shared-tree-select {
  position: relative;
  display: inline-block;
  width: 100%;
}

.shared-tree-select :deep(.el-select) {
  width: 100%;
}
</style>
