<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_orgs') }}</span>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :filter-panel="false"
      :columns="columns"
      :fetch="fetchOrgs"
      storage-key="platform.orgs"
      title="平台部门"
      tree
      :pageable="false"
      io-base="/orgs"
      importable
    >
      <template #toolbar>
        <el-button v-permission="'org:manage'" type="primary" @click="openCreate">
          <el-icon><Plus /></el-icon> {{ t('actions.createOrg') }}
        </el-button>
      </template>
      <template #cell-enabled="{ row }: any">
        <el-switch
          v-permission="'org:manage'"
          v-model="row.enabled"
          :loading="row._switching"
          :active-text="t('common.enabled')"
          :inactive-text="t('common.disabled')"
          inline-prompt
          @change="(val: any) => toggleEnabled(row, val)"
        />
      </template>
      <template #cell-remark="{ row }: any">{{ row.remark || '-' }}</template>
      <template #cell-nature="{ row }: any">{{ row.nature || '-' }}</template>
      <template #actions="{ row }: any">
        <el-button v-permission="'org:manage'" link type="primary" :disabled="!row.enabled" @click="openCreateChild(row)">{{ t('actions.createChildOrg') }}</el-button>
        <el-button v-permission="'org:manage'" link type="primary" @click="openEdit(row)">{{ t('common.edit') }}</el-button>
        <el-button v-permission="'org:manage'" link type="danger" @click="remove(row)">{{ t('common.delete') }}</el-button>
      </template>
    </DataTable>
  </el-card>

  <ResizableDialog
    v-model="dialogVisible"
    :title="editingId ? '编辑部门' : (parentLocked ? '新建子部门' : '新建部门')"
    width="520px"
    @closed="onDialogClosed"
  >
    <el-form ref="formRef" :model="form" :rules="rules" label-width="90px">
      <el-form-item label="部门名称" prop="name">
        <el-input v-model="form.name" maxlength="100" show-word-limit placeholder="例如：公司、门店、仓库" />
      </el-form-item>
      <el-form-item label="部门编码" prop="code">
        <el-input v-model="form.code" maxlength="100" show-word-limit placeholder="例如：company、store、warehouse" />
      </el-form-item>
      <el-form-item label="部门性质">
        <el-input v-model="form.nature" maxlength="30" show-word-limit placeholder="例如：总部、门店、仓库" />
      </el-form-item>
      <el-form-item label="上级部门">
        <TreeSelect
          v-model="form.parent_id"
          :fetch="fetchParentTree"
          node-key="id"
          :disabled="parentLocked"
          :clearable="!parentLocked"
          check-strictly
          default-expand-all
          :render-after-expand="false"
          :props="{ label: 'name', children: 'children', value: 'id' }"
          placeholder="不选择表示顶级部门"
          style="width: 100%"
        />
      </el-form-item>
      <el-form-item label="排序">
        <el-input-number v-model="form.sort" :min="0" :step="10" style="width: 160px" />
      </el-form-item>
      <el-form-item label="状态">
        <el-switch v-model="form.enabled" :active-text="t('common.enabled')" :inactive-text="t('common.disabled')" inline-prompt />
      </el-form-item>
      <el-form-item label="备注">
        <el-input v-model="form.remark" type="textarea" :rows="3" maxlength="255" show-word-limit placeholder="可选" />
      </el-form-item>
    </el-form>
    <template #footer>
      <el-button @click="dialogVisible = false">取消</el-button>
      <el-button type="primary" :loading="saving" @click="save">保存</el-button>
    </template>
  </ResizableDialog>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import TreeSelect from '@shared/components/TreeSelect.vue'
import { createOrg, deleteOrg, getOrgs, updateOrg } from '../../../api'
import type { Org, OrgPayload } from '../../../types/api'
import type { TableColumn } from '@shared/types/table'
import { t } from '@shared/i18n'

const tableRef = ref()
const orgs = ref<Org[]>([])
const saving = ref(false)
const dialogVisible = ref(false)
const editingId = ref<string | null>(null)
const parentLocked = ref(false)
const formRef = ref()
const form = reactive({
  name: '',
  code: '',
  nature: '',
  parent_id: '',
  sort: 0,
  remark: '',
  enabled: true
})

const columns: TableColumn[] = [
  { prop: 'name', label: '部门名称', minWidth: 220 },
  { prop: 'code', label: '部门编码', minWidth: 180 },
  { prop: 'nature', label: '部门性质', width: 120, slot: 'nature' },
  { prop: 'sort', label: '排序', width: 100 },
  { prop: 'enabled', label: '状态', width: 120, slot: 'enabled', filterType: 'bool' },
  { prop: 'remark', label: '备注', minWidth: 220, slot: 'remark' },
  { prop: 'created_at', label: '创建时间', minWidth: 180, filterType: 'date' },
  { prop: 'actions', label: '操作', width: 250, action: true }
]

const rules = {
  name: [{ required: true, message: '请输入部门名称', trigger: 'blur' }],
  code: [{ required: true, message: '请输入部门编码', trigger: 'blur' }]
}

function buildTree(items: Org[]): Org[] {
  const byId = new Map<string, Org>()
  items.forEach((item) => byId.set(String(item.id), { ...item, id: String(item.id), children: [] }))
  const roots: Org[] = []
  byId.forEach((node) => {
    const parent = node.parent_id ? byId.get(String(node.parent_id)) : null
    if (parent) parent.children!.push(node)
    else roots.push(node)
  })
  return roots
}

const excludedParentIds = computed(() => {
  const excluded = new Set<string>()
  if (!editingId.value) return excluded
  excluded.add(String(editingId.value))
  let changed = true
  while (changed) {
    changed = false
    for (const org of orgs.value) {
      const parentId = org.parent_id ? String(org.parent_id) : ''
      if (parentId && excluded.has(parentId) && !excluded.has(String(org.id))) {
        excluded.add(String(org.id))
        changed = true
      }
    }
  }
  return excluded
})

/** shared TreeSelect 每次展开时重新拉部门，动态过滤停用节点、自身及后代。 */
async function fetchParentTree() {
  const items = await getOrgs()
  orgs.value = items
  const filter = (nodes: Org[]): Org[] =>
    nodes
      .filter((node) => node.enabled !== false || String(node.id) === String(form.parent_id))
      .filter((node) => !excludedParentIds.value.has(String(node.id)))
      .map((node) => ({ ...node, children: filter(node.children || []) }))
  return filter(buildTree(items))
}

async function fetchOrgs(params?: any) {
  const items = await getOrgs(params)
  orgs.value = items
  return { items: buildTree(items), total: items.length }
}

function resetForm() {
  form.name = ''
  form.code = ''
  form.nature = ''
  form.parent_id = ''
  form.sort = 0
  form.remark = ''
  form.enabled = true
}

/** 关闭弹窗即丢弃未保存的编辑，下次打开从行数据重建。 */
function onDialogClosed() {
  resetForm()
  editingId.value = null
  parentLocked.value = false
  formRef.value?.clearValidate()
}

function openCreate() {
  editingId.value = null
  parentLocked.value = false
  resetForm()
  dialogVisible.value = true
}

function openCreateChild(row: Org) {
  editingId.value = null
  parentLocked.value = true
  resetForm()
  form.parent_id = row.id
  dialogVisible.value = true
}

function openEdit(row: Org) {
  editingId.value = row.id
  parentLocked.value = false
  resetForm()
  form.name = row.name
  form.code = row.code
  form.nature = row.nature || ''
  form.parent_id = row.parent_id || ''
  form.sort = row.sort
  form.remark = row.remark || ''
  form.enabled = row.enabled
  dialogVisible.value = true
}

async function save() {
  await formRef.value.validate()
  saving.value = true
  try {
    const payload: OrgPayload = {
      name: form.name,
      code: form.code,
      nature: form.nature || null,
      parent_id: form.parent_id || null,
      sort: form.sort,
      remark: form.remark,
      enabled: form.enabled
    }
    if (editingId.value) {
      await updateOrg(editingId.value, payload)
      ElMessage.success('已更新')
    } else {
      await createOrg(payload)
      ElMessage.success('已创建')
    }
    dialogVisible.value = false
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  } finally {
    saving.value = false
  }
}

async function toggleEnabled(row: Org, value: boolean) {
  const action = value ? '启用' : '停用'
  row._switching = true
  try {
    await ElMessageBox.confirm(`确定要${action}部门「${row.name}」吗？`, '提示', { type: 'warning' })
  } catch {
    row.enabled = !value
    row._switching = false
    return
  }
  try {
    await updateOrg(row.id, {
      name: row.name,
      code: row.code,
      nature: row.nature || null,
      parent_id: row.parent_id || null,
      sort: row.sort,
      remark: row.remark || '',
      enabled: value
    })
    ElMessage.success(`已${action}部门`)
  } catch {
    row.enabled = !value
  } finally {
    row._switching = false
  }
}

async function remove(row: Org) {
  try {
    await ElMessageBox.confirm(`确认删除部门「${row.name}」？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  try {
    await deleteOrg(row.id)
    ElMessage.success('已删除')
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  }
}
</script>
