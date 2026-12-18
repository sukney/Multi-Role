<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_roles') }}</span>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchRoles"
      storage-key="platform.roles"
      title="平台角色"
      io-base="/roles"
      importable
    >
      <template #toolbar>
        <el-button v-permission="'role:manage'" type="primary" @click="openCreate">
          <el-icon><Plus /></el-icon> {{ t('actions.createRole') }}
        </el-button>
      </template>
      <template #cell-enabled="{ row }: any">
        <el-switch
          v-permission="'role:manage'"
          v-model="row.enabled"
          :loading="row._switching"
          :disabled="row.code === 'admin'"
          :active-text="t('common.enabled')"
          :inactive-text="t('common.disabled')"
          inline-prompt
          @change="(val: any) => toggleEnabled(row, val)"
        />
      </template>
      <template #cell-description="{ row }: any">{{ row.description || '-' }}</template>
      <template #cell-data_scope="{ row }: any">
        <el-tag size="small">{{ scopeLabel(row.data_scope) }}</el-tag>
        <span v-if="row.data_scope === 'custom'" class="muted org-scope-names">
          {{ customOrgNames(row) || t('status.noOrgs') }}
        </span>
      </template>
      <template #actions="{ row }: any">
        <el-button v-permission="'role:manage'" link type="primary" @click="openMenus(row)">{{ t('actions.assignMenus') }}</el-button>
        <el-button v-permission="'role:manage'" link type="primary" @click="openEdit(row)">{{ t('common.edit') }}</el-button>
        <el-button v-permission="'role:manage'" link type="danger" @click="remove(row)">{{ t('common.delete') }}</el-button>
      </template>
    </DataTable>
  </el-card>

  <ResizableDialog v-model="dialogVisible" destroyOnClose :title="editingId ? '编辑角色' : '新建角色'" width="560px" @closed="onDialogClosed">
    <el-form ref="formRef" :model="form" :rules="rules" label-width="90px">
      <el-form-item label="角色名称" prop="name">
        <el-input v-model="form.name" maxlength="100" show-word-limit placeholder="例如：系统管理员" />
      </el-form-item>
      <el-form-item label="角色编码" prop="code">
        <el-input v-model="form.code" maxlength="100" show-word-limit placeholder="例如：admin" />
      </el-form-item>
      <el-form-item label="描述">
        <el-input v-model="form.description" type="textarea" :rows="3" maxlength="255" show-word-limit placeholder="可选" />
      </el-form-item>
      <el-form-item label="状态">
        <el-switch
          v-model="form.enabled"
          :disabled="form.code === 'admin'"
          :active-text="t('common.enabled')"
          :inactive-text="t('common.disabled')"
          inline-prompt
        />
      </el-form-item>
      <el-form-item label="数据权限" prop="data_scope">
        <el-select v-model="form.data_scope" style="width: 100%">
          <el-option
            v-for="option in dataScopeOptions"
            :key="option.value"
            :label="option.label"
            :value="option.value"
          />
        </el-select>
      </el-form-item>
      <el-form-item v-if="form.data_scope === 'custom'" label="选择部门" prop="org_ids">
        <TreeSelect
          v-model="form.org_ids"
          :fetch="fetchOrgTree"
          node-key="id"
          multiple
          show-checkbox
          check-strictly
          default-expand-all
          :render-after-expand="false"
          :props="{ label: 'name', children: 'children' }"
          placeholder="可选择部门及其子级"
          style="width: 100%"
        />
        <div v-if="orgLoadError" class="page-tip">
          {{ orgLoadError }}
          <el-button link type="primary" @click="loadOrgs">重新加载</el-button>
        </div>
        <div v-else-if="!loadingOrgs && !orgs.length" class="page-tip">暂无可选部门，请先在部门管理中创建。</div>
      </el-form-item>
    </el-form>
    <template #footer>
      <el-button @click="dialogVisible = false">取消</el-button>
      <el-button type="primary" :loading="saving" @click="save">保存</el-button>
    </template>
  </ResizableDialog>

  <ResizableDialog v-model="menuVisible" :title="`分配菜单与按钮权限 - ${currentRole?.name || ''}`" width="640px">
    <div class="page-tip">勾选该角色登录平台后台后可见的菜单与按钮，目录由「菜单管理」维护。</div>
    <div class="menu-permission-toolbar">
      <el-input v-model="menuKeyword" clearable placeholder="搜索菜单名称或权限码" />
      <el-radio-group v-model="menuFilter">
        <el-radio-button value="all">全部</el-radio-button>
        <el-radio-button value="unassigned">未授权</el-radio-button>
        <el-radio-button value="button">仅按钮</el-radio-button>
      </el-radio-group>
    </div>
    <div class="page-tip menu-selection-summary">
      已选页面 {{ selectedPageCount }} / {{ pageCount }} · 已选按钮 {{ selectedButtonCount }} / {{ buttonCount }}
    </div>
    <el-tree
      v-if="menus.length"
      ref="menuTreeRef"
      :data="menuTree"
      node-key="id"
      show-checkbox
      check-strictly
      default-expand-all
      :props="{ label: 'display_name', children: 'children' }"
      :filter-node-method="filterMenuNode"
      @check="onMenuCheck"
    />
    <el-empty v-else description="尚未配置平台菜单" :image-size="80" />
    <template #footer>
      <el-button @click="menuVisible = false">取消</el-button>
      <el-button type="primary" :loading="savingMenus" @click="saveMenus">保存</el-button>
    </template>
  </ResizableDialog>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import TreeSelect from '@shared/components/TreeSelect.vue'
import {
  createRole,
  deleteRole,
  getOrgs,
  getMenus,
  getRoleMenus,
  getRoles,
  setRoleMenus,
  updateRole
} from '../../../api'
import type { DataScope, Org, MenuNode } from '../../../types/api'
import type { TableColumn } from '@shared/types/table'
import { t } from '@shared/i18n'

const tableRef = ref()
const saving = ref(false)
const dialogVisible = ref(false)
const editingId = ref<any>(null)
const formRef = ref()
const form = reactive({
  name: '',
  code: '',
  description: '',
  data_scope: 'all' as DataScope,
  org_ids: [] as string[],
  enabled: true
})

const currentRole = ref<any>(null)
const orgs = ref<Org[]>([])
const loadingOrgs = ref(false)
const orgLoadError = ref('')
const dataScopeOptions = computed<Array<{ value: DataScope; label: string }>>(() => [
  { value: 'all', label: t('status.scopeAll') },
  { value: 'org', label: t('status.scopeOrg') },
  { value: 'org_and_children', label: t('status.scopeOrgAndChildren') },
  { value: 'custom', label: t('status.scopeCustom') },
  { value: 'self', label: t('status.scopeSelf') }
])

const menus = ref<MenuNode[]>([])
const menuVisible = ref(false)
const savingMenus = ref(false)
const menuTreeRef = ref()
const menuKeyword = ref('')
const menuFilter = ref<'all' | 'unassigned' | 'button'>('all')
const selectedMenuIds = ref<Set<string>>(new Set())

const columns: TableColumn[] = [
  { prop: 'name', label: '角色名称', minWidth: 160 },
  { prop: 'code', label: '角色编码', minWidth: 160 },
  { prop: 'description', label: '描述', minWidth: 220, slot: 'description' },
  { prop: 'data_scope', label: '数据权限', minWidth: 240, slot: 'data_scope', filterable: false, sortable: false },
  { prop: 'enabled', label: '状态', width: 120, slot: 'enabled', filterType: 'bool' },
  { prop: 'actions', label: '操作', width: 230, action: true }
]

function buildOrgTree(items: Org[], selectedIds: Array<string | number>): Org[] {
  const byId = new Map<string, Org>()
  items.forEach((org) => byId.set(String(org.id), { ...org, id: String(org.id), children: [] }))
  const roots: Org[] = []
  byId.forEach((node) => {
    const parentKey = node.parent_id === null || node.parent_id === undefined ? '' : String(node.parent_id)
    const parent = parentKey ? byId.get(parentKey) : null
    if (parent) parent.children!.push(node)
    else roots.push(node)
  })
  const selected = new Set(selectedIds.map(String))
  const filter = (nodes: Org[]): Org[] =>
    nodes.flatMap((node) => {
      const children = filter(node.children || [])
      const isSelected = selected.has(node.id)
      if (node.enabled === false && !isSelected && children.length === 0) return []
      return [{
        ...node,
        name: node.enabled === false ? `${node.name}（已停用）` : node.name,
        disabled: node.enabled === false && !isSelected,
        children
      }]
    })
  return filter(roots)
}

const orgNameMap = computed(
  () => new Map(orgs.value.map((org) => [String(org.id), org.name]))
)

function scopeLabel(scope: DataScope) {
  return dataScopeOptions.value.find((option) => option.value === scope)?.label || scope
}

function customOrgNames(row: { org_ids?: string[] }) {
  return (row.org_ids || [])
    .map((id) => orgNameMap.value.get(String(id)) || id)
    .join('、')
}

/** 部门随时可能在部门管理中新增，角色弹窗每次打开都重新拉取，避免缓存的空树。 */
let orgLoadPromise: Promise<Org[]> | null = null
function loadOrgs(): Promise<Org[]> {
  if (orgLoadPromise) return orgLoadPromise
  loadingOrgs.value = true
  orgLoadError.value = ''
  orgLoadPromise = (async () => {
    try {
      orgs.value = await getOrgs()
    } catch {
      orgLoadError.value = '部门加载失败，请重试。'
    } finally {
      loadingOrgs.value = false
      orgLoadPromise = null
    }
    return orgs.value
  })()
  return orgLoadPromise
}

/** shared TreeSelect 每次展开时调用，树和已选部门标签都跟随最新部门数据。 */
async function fetchOrgTree() {
  await loadOrgs()
  return buildOrgTree(orgs.value, form.org_ids)
}

onMounted(loadOrgs)
const menuTree = computed(() => {
  const byId = new Map<string, any>()
  menus.value.forEach((m) => byId.set(m.id, {
    ...m,
    display_name: m.menu_type === 'button' && m.perm_code ? `${m.name} · ${m.perm_code}` : m.name,
    children: []
  }))
  const roots: any[] = []
  byId.forEach((node) => {
    const parent = node.parent_id ? byId.get(node.parent_id) : null
    if (parent) parent.children.push(node)
    else roots.push(node)
  })
  return roots
})

const menuById = computed(() => {
  const result = new Map<string, any>()
  const walk = (nodes: any[]) => nodes.forEach((node) => {
    result.set(node.id, node)
    if (node.children?.length) walk(node.children)
  })
  walk(menuTree.value)
  return result
})
const pageCount = computed(() => menus.value.filter((menu) => menu.menu_type === 'menu').length)
const buttonCount = computed(() => menus.value.filter((menu) => menu.menu_type === 'button').length)
const selectedPageCount = computed(() =>
  menus.value.filter((menu) => menu.menu_type === 'menu' && selectedMenuIds.value.has(menu.id)).length
)
const selectedButtonCount = computed(() =>
  menus.value.filter((menu) => menu.menu_type === 'button' && selectedMenuIds.value.has(menu.id)).length
)

watch([menuKeyword, menuFilter], () => {
  nextTick(() => menuTreeRef.value?.filter(menuKeyword.value))
})

function filterMenuNode(_value: string, data: any) {
  const keyword = menuKeyword.value.trim().toLowerCase()
  if (keyword && !`${data.name || ''} ${data.perm_code || ''}`.toLowerCase().includes(keyword)) return false
  if (menuFilter.value === 'button') return data.menu_type === 'button'
  if (menuFilter.value === 'unassigned') return !selectedMenuIds.value.has(data.id)
  return true
}

const rules = {
  name: [{ required: true, message: '请输入角色名称', trigger: 'blur' }],
  code: [{ required: true, message: '请输入角色编码', trigger: 'blur' }],
  org_ids: [{
    trigger: 'change',
    validator: (_rule: unknown, value: string[], callback: (error?: Error) => void) => {
      if (form.data_scope === 'custom' && (!value || !value.length)) {
        callback(new Error('请至少选择一个部门'))
        return
      }
      callback()
    }
  }]
}

const fetchRoles = (q: any) => getRoles(q)

function resetForm() {
  form.name = ''
  form.code = ''
  form.description = ''
  form.data_scope = 'all'
  form.org_ids = []
  form.enabled = true
}

/** 关闭弹窗即丢弃未保存的编辑，避免失败值在下次打开时残留。 */
function onDialogClosed() {
  resetForm()
  editingId.value = null
  formRef.value?.clearValidate()
}

async function openCreate() {
  editingId.value = null
  resetForm()
  await loadOrgs()
  dialogVisible.value = true
}

async function openEdit(row: any) {
  editingId.value = row.id
  resetForm()
  form.name = row.name
  form.code = row.code
  form.description = row.description || ''
  form.data_scope = row.data_scope || 'all'
  form.org_ids = [...(row.org_ids || [])].map(String)
  form.enabled = row.enabled
  await loadOrgs()
  dialogVisible.value = true
}

async function save() {
  await formRef.value.validate()
  if (form.data_scope === 'custom' && !form.org_ids.length) {
    ElMessage.warning('请至少选择一个部门')
    return
  }
  saving.value = true
  try {
    const payload = {
      name: form.name,
      code: form.code,
      description: form.description,
      data_scope: form.data_scope,
      org_ids: form.data_scope === 'custom' ? form.org_ids : [],
      enabled: form.enabled
    }
    if (editingId.value) {
      await updateRole(editingId.value, payload)
      ElMessage.success('已更新')
    } else {
      await createRole(payload)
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

async function toggleEnabled(row: any, value: boolean) {
  if (row.code === 'admin') {
    row.enabled = !value
    return
  }
  const action = value ? '启用' : '停用'
  row._switching = true
  try {
    await ElMessageBox.confirm(`确定要${action}角色「${row.name}」吗？`, '提示', { type: 'warning' })
  } catch {
    row.enabled = !value
    row._switching = false
    return
  }
  try {
    await updateRole(row.id, {
      name: row.name,
      code: row.code,
      description: row.description || '',
      data_scope: row.data_scope,
      org_ids: row.data_scope === 'custom' ? row.org_ids || [] : [],
      enabled: value
    })
    ElMessage.success(`已${action}角色`)
  } catch {
    row.enabled = !value
  } finally {
    row._switching = false
  }
}

async function remove(row: any) {
  try {
    await ElMessageBox.confirm(`确认删除角色「${row.name}」？将解除用户关联并移除角色权限，用户账号不会被删除。`, '提示', {
      type: 'warning'
    })
  } catch {
    return
  }
  try {
    await deleteRole(row.id)
    ElMessage.success('已删除')
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  }
}

async function openMenus(row: any) {
  currentRole.value = row
  menuKeyword.value = ''
  menuFilter.value = 'all'
  try {
    const [catalog, assigned] = await Promise.all([
      getMenus(),
      getRoleMenus(row.id)
    ])
    menus.value = catalog.filter((menu) => menu.scope === 'platform')
    selectedMenuIds.value = new Set(assigned.map(String))
    menuVisible.value = true
    await nextTick()
    menuTreeRef.value?.setCheckedKeys([...selectedMenuIds.value])
    menuTreeRef.value?.filter(menuKeyword.value)
  } catch {
    // 拦截器已提示
  }
}

async function saveMenus() {
  savingMenus.value = true
  try {
    const ids = [...selectedMenuIds.value]
    await setRoleMenus(currentRole.value.id, ids)
    ElMessage.success(`菜单与 ${selectedButtonCount.value} 个按钮权限已保存，该角色用户重新登录后生效`)
    menuVisible.value = false
  } catch {
    // 拦截器已提示
  } finally {
    savingMenus.value = false
  }
}

// 收集某节点下所有子孙节点的 id
function collectChildIds(nodes: any[]): string[] {
  const ids: string[] = []
  const walk = (list: any[]) =>
    list.forEach((n) => {
      ids.push(n.id)
      if (n.children && n.children.length) walk(n.children)
    })
  walk(nodes)
  return ids
}

// 勾选父节点时级联全选/取消全部子孙（保留 check-strictly，使勾选集合精确）
let suppressMenuCheck = false
function onMenuCheck(data: any, info: { checkedKeys: any[] }) {
  if (suppressMenuCheck) return
  const tree = menuTreeRef.value
  if (!tree) return
  selectedMenuIds.value = new Set(info.checkedKeys.map(String))
  const nowChecked = selectedMenuIds.value.has(data.id)
  const source = menuById.value.get(data.id) || data
  suppressMenuCheck = true
  try {
    collectChildIds(source.children || []).forEach((id) => tree.setChecked(id, nowChecked, false))
  } finally {
    suppressMenuCheck = false
  }
  selectedMenuIds.value = new Set(tree.getCheckedKeys().map(String))
  tree.filter(menuKeyword.value)
}
</script>

<style scoped>
.org-scope-names {
  margin-left: 8px;
}
.menu-permission-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 12px 0 8px;
}
.menu-permission-toolbar .el-input {
  flex: 1;
}
.menu-selection-summary {
  margin-bottom: 8px;
}
</style>
