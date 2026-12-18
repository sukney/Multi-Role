<template>
  <el-card shadow="never" class="dictionary-card">
    <template #header>
      <div class="dictionary-heading">
        <div>
          <h2>{{ t('dictionary.title') }}</h2>
          <p>{{ t('dictionary.description') }}</p>
        </div>
        <el-tag v-if="readOnly" type="info">{{ t('dictionary.readOnly') }}</el-tag>
      </div>
    </template>

    <div class="dictionary-layout">
      <section class="type-panel">
        <div class="panel-toolbar">
          <el-input v-model="keyword" :placeholder="t('dictionary.keyword')" clearable @change="loadTypes" />
          <el-button v-if="!readOnly" v-permission="'dictionary:manage'" type="primary" @click="openType()">
            {{ t('dictionary.createType') }}
          </el-button>
        </div>
        <el-table ref="typeTableRef" :data="types" row-key="id" highlight-current-row @current-change="selectType" v-loading="typesLoading">
          <el-table-column prop="code" :label="t('dictionary.typeCode')" min-width="130" />
          <el-table-column prop="name" :label="t('dictionary.typeName')" min-width="120" />
          <el-table-column prop="item_count" :label="t('dictionary.itemCount')" width="90" />
          <el-table-column :label="t('common.enabled')" width="75">
            <template #default="{ row }">
              <el-tag :type="row.enabled ? 'success' : 'info'" size="small">
                {{ row.enabled ? t('common.enabled') : t('common.disabled') }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column v-if="!readOnly" :label="t('common.actions')" width="130">
            <template #default="{ row }">
              <el-button v-permission="'dictionary:manage'" link type="primary" @click.stop="openType(row)">{{ t('common.edit') }}</el-button>
              <el-button v-permission="'dictionary:manage'" link type="danger" @click.stop="removeType(row)">{{ t('common.delete') }}</el-button>
            </template>
          </el-table-column>
        </el-table>
      </section>

      <section class="item-panel">
        <div class="panel-toolbar">
          <strong>{{ selectedType?.name || t('dictionary.items') }}</strong>
          <div>
            <el-input v-model="itemKeyword" :placeholder="t('dictionary.keyword')" clearable style="width: 190px" @change="loadItems" />
            <el-button v-if="!readOnly" v-permission="'dictionary:manage'" type="primary" :disabled="!selectedType" @click="openItem()">
              {{ t('dictionary.createItem') }}
            </el-button>
          </div>
        </div>
        <el-table :data="items" v-loading="itemsLoading">
          <el-table-column prop="value" :label="t('dictionary.value')" min-width="120" />
          <el-table-column prop="label" :label="t('dictionary.label')" min-width="120" />
          <el-table-column :label="t('dictionary.tagType')" width="110">
            <template #default="{ row }"><el-tag :type="tagType(row.tag_type)" size="small">{{ row.tag_type }}</el-tag></template>
          </el-table-column>
          <el-table-column prop="sort" :label="t('dictionary.sort')" width="75" />
          <el-table-column :label="t('common.enabled')" width="75">
            <template #default="{ row }">
              <el-tag :type="row.enabled ? 'success' : 'info'" size="small">
                {{ row.enabled ? t('common.enabled') : t('common.disabled') }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column v-if="!readOnly" :label="t('common.actions')" width="130">
            <template #default="{ row }">
              <el-button v-permission="'dictionary:manage'" link type="primary" @click="openItem(row)">{{ t('common.edit') }}</el-button>
              <el-button v-permission="'dictionary:manage'" link type="danger" @click="removeItem(row)">{{ t('common.delete') }}</el-button>
            </template>
          </el-table-column>
        </el-table>
      </section>
    </div>

    <el-dialog v-model="typeDialog" :title="typeForm.id ? t('dictionary.editType') : t('dictionary.createType')" width="480px" destroy-on-close @closed="resetTypeForm">
      <el-form :model="typeForm" label-width="100px">
        <el-form-item :label="t('dictionary.typeCode')" required>
          <el-input v-model="typeForm.code" :disabled="Boolean(typeForm.id)" />
        </el-form-item>
        <el-form-item :label="t('dictionary.typeName')" required>
          <el-input v-model="typeForm.name" />
        </el-form-item>
        <el-form-item :label="t('dictionary.typeDescription')">
          <el-input v-model="typeForm.description" type="textarea" />
        </el-form-item>
        <el-form-item :label="t('common.enabled')"><el-switch v-model="typeForm.enabled" /></el-form-item>
        <el-form-item :label="t('dictionary.sort')"><el-input-number v-model="typeForm.sort" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="typeDialog = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="saveType">{{ t('common.save') }}</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="itemDialog" :title="itemForm.id ? t('dictionary.editItem') : t('dictionary.createItem')" width="480px" destroy-on-close @closed="resetItemForm">
      <el-form :model="itemForm" label-width="100px">
        <el-form-item :label="t('dictionary.value')" required><el-input v-model="itemForm.value" /></el-form-item>
        <el-form-item :label="t('dictionary.label')" required><el-input v-model="itemForm.label" /></el-form-item>
        <el-form-item :label="t('dictionary.tagType')">
          <el-select v-model="itemForm.tag_type">
            <el-option v-for="tag in tags" :key="tag" :label="tag" :value="tag" />
          </el-select>
        </el-form-item>
        <el-form-item :label="t('common.enabled')"><el-switch v-model="itemForm.enabled" /></el-form-item>
        <el-form-item :label="t('dictionary.sort')"><el-input-number v-model="itemForm.sort" /></el-form-item>
        <el-form-item :label="t('dictionary.extra')"><el-input v-model="extraJson" type="textarea" :rows="3" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="itemDialog = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="saveItem">{{ t('common.save') }}</el-button>
      </template>
    </el-dialog>
  </el-card>
</template>

<script setup lang="ts">
import { nextTick, onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import type { DictionaryItem, DictionaryItemPayload, DictionaryType, DictionaryTypePayload } from '../types/dictionary'
import { t } from '../i18n'

const props = withDefaults(defineProps<{
  readOnly?: boolean
  listTypes: (keyword?: string) => Promise<DictionaryType[]>
  listItems: (typeCode?: string, keyword?: string) => Promise<DictionaryItem[]>
  createType?: (data: DictionaryTypePayload) => Promise<unknown>
  updateType?: (id: string, data: DictionaryTypePayload) => Promise<unknown>
  deleteType?: (id: string) => Promise<unknown>
  createItem?: (data: DictionaryItemPayload) => Promise<unknown>
  updateItem?: (id: string, data: DictionaryItemPayload) => Promise<unknown>
  deleteItem?: (id: string) => Promise<unknown>
}>(), { readOnly: false })

const tags = ['primary', 'success', 'warning', 'danger', 'info']
const types = ref<DictionaryType[]>([])
const typeTableRef = ref()
const items = ref<DictionaryItem[]>([])
const selectedType = ref<DictionaryType | null>(null)
const keyword = ref('')
const itemKeyword = ref('')
const typesLoading = ref(false)
const itemsLoading = ref(false)
const saving = ref(false)
const typeDialog = ref(false)
const itemDialog = ref(false)
const extraJson = ref('{}')
const typeForm = reactive<DictionaryTypePayload & { id?: string }>({ code: '', name: '', description: '', enabled: true, sort: 0 })
const itemForm = reactive<DictionaryItemPayload & { id?: string }>({ type_id: '', value: '', label: '', tag_type: 'info', extra: {}, enabled: true, sort: 0 })

function tagType(tag: string): any {
  return tags.includes(tag) ? tag : 'info'
}

async function loadTypes() {
  typesLoading.value = true
  try {
    const previousId = selectedType.value?.id
    types.value = await props.listTypes(keyword.value || undefined)
    const nextType = types.value.find((type) => type.id === previousId) || types.value[0] || null
    selectedType.value = nextType
    await nextTick()
    typeTableRef.value?.setCurrentRow(nextType)
    if (nextType?.id !== previousId) await loadItems()
  } finally {
    typesLoading.value = false
  }
}

async function selectType(type: DictionaryType | null) {
  if (!type || type.id === selectedType.value?.id) return
  selectedType.value = type
  await loadItems()
}

async function loadItems() {
  if (!selectedType.value) {
    items.value = []
    return
  }
  itemsLoading.value = true
  try {
    items.value = await props.listItems(selectedType.value.code, itemKeyword.value || undefined)
  } finally {
    itemsLoading.value = false
  }
}

/** 关闭弹窗即丢弃未保存的编辑，避免失败值在下次打开时残留。 */
function resetTypeForm() {
  Object.assign(typeForm, { id: undefined, code: '', name: '', description: '', enabled: true, sort: 0 })
}

function resetItemForm() {
  Object.assign(itemForm, { id: undefined, type_id: selectedType.value?.id || '', value: '', label: '', tag_type: 'info', extra: {}, enabled: true, sort: 0 })
  extraJson.value = '{}'
}

function openType(row?: DictionaryType) {
  resetTypeForm()
  Object.assign(typeForm, { id: row?.id, code: row?.code || '', name: row?.name || '', description: row?.description || '', enabled: row?.enabled ?? true, sort: row?.sort || 0 })
  typeDialog.value = true
}

async function saveType() {
  if (!typeForm.code.trim() || !typeForm.name.trim()) {
    ElMessage.error(t('dictionary.required'))
    return
  }
  saving.value = true
  try {
    const payload = { ...typeForm }
    delete payload.id
    if (typeForm.id) await props.updateType?.(typeForm.id, payload)
    else await props.createType?.(payload)
    typeDialog.value = false
    await loadTypes()
  } finally {
    saving.value = false
  }
}

async function removeType(row: DictionaryType) {
  try {
    await ElMessageBox.confirm(t('dictionary.deleteTypeConfirm', { code: row.code }), t('common.confirm'), { type: 'warning' })
    await props.deleteType?.(row.id)
    if (selectedType.value?.id === row.id) selectedType.value = null
    await loadTypes()
  } catch { /* 用户取消 */ }
}

function openItem(row?: DictionaryItem) {
  resetItemForm()
  Object.assign(itemForm, {
    id: row?.id,
    type_id: row?.type_id || selectedType.value?.id || '',
    value: row?.value || '', label: row?.label || '', tag_type: row?.tag_type || 'info',
    // 深拷贝，避免编辑弹窗里的 extra 与列表行共用引用，保存失败后污染行数据。
    extra: row?.extra ? JSON.parse(JSON.stringify(row.extra)) : {},
    enabled: row?.enabled ?? true, sort: row?.sort || 0
  })
  extraJson.value = JSON.stringify(itemForm.extra, null, 2)
  itemDialog.value = true
}

async function saveItem() {
  if (!itemForm.value.trim() || !itemForm.label.trim()) {
    ElMessage.error(t('dictionary.required'))
    return
  }
  let extra: Record<string, unknown>
  try {
    extra = JSON.parse(extraJson.value || '{}')
    if (!extra || Array.isArray(extra) || typeof extra !== 'object') throw new Error()
  } catch {
    ElMessage.error(t('settings.invalidJson'))
    return
  }
  saving.value = true
  try {
    const payload = { ...itemForm, extra }
    delete payload.id
    if (itemForm.id) await props.updateItem?.(itemForm.id, payload)
    else await props.createItem?.(payload)
    itemDialog.value = false
    await loadItems()
    await loadTypes()
  } finally {
    saving.value = false
  }
}

async function removeItem(row: DictionaryItem) {
  try {
    await ElMessageBox.confirm(t('dictionary.deleteItemConfirm', { value: row.value }), t('common.confirm'), { type: 'warning' })
    await props.deleteItem?.(row.id)
    await loadItems()
    await loadTypes()
  } catch { /* 用户取消 */ }
}

onMounted(loadTypes)
</script>

<style scoped>
.dictionary-heading, .panel-toolbar { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.dictionary-heading h2 { margin: 0 0 6px; }
.dictionary-heading p { margin: 0; color: var(--text-secondary); font-size: 13px; }
.dictionary-layout { display: grid; grid-template-columns: minmax(420px, 2fr) minmax(420px, 3fr); gap: 18px; margin-top: 18px; }
.type-panel, .item-panel { min-width: 0; }
.panel-toolbar { margin-bottom: 12px; }
.panel-toolbar > div { display: flex; gap: 10px; }
@media (max-width: 1200px) { .dictionary-layout { grid-template-columns: 1fr; } }
</style>
