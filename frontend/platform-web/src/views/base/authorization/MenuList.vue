<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_menus') }}</span>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchMenus"
      :pageable="false"
      tree
      storage-key="platform.menus"
      title="平台菜单"
      io-base="/menus"
      importable
    >
      <template #toolbar>
        <el-button v-permission="'menu:read'" @click="openPermissionCatalog">权限目录</el-button>
        <el-button v-permission="'menu:manage'" type="primary" @click="openCreate()">
          <el-icon><Plus /></el-icon> {{ t('actions.createMenu') }}
        </el-button>
      </template>
      <template #cell-name="{ row }: any">
        <el-icon style="vertical-align: middle; margin-right: 6px">
          <component :is="row.icon || 'Menu'" />
        </el-icon>
        {{ row.name }}
      </template>
      <template #cell-menu_type="{ row }: any">
        <el-tag :type="typeTag(row.menu_type)" size="small">{{ typeLabel(row.menu_type) }}</el-tag>
      </template>
      <template #actions="{ row }: any">
        <el-button v-permission="'menu:manage'" link type="primary" @click="openEdit(row)">{{ t('common.edit') }}</el-button>
        <el-button v-permission="'menu:manage'" link type="danger" @click="remove(row)">{{ t('common.delete') }}</el-button>
      </template>
    </DataTable>

    <div class="page-tip" style="margin: 12px 0 0">
      这里维护平台后台自身的菜单，平台角色可在「角色管理」中分配这些菜单。
    </div>
  </el-card>

  <el-drawer v-model="catalogVisible" title="平台权限目录" size="720px">
    <div class="catalog-filters">
      <el-input v-model="catalogKeyword" clearable placeholder="搜索权限码、接口或按钮" />
      <el-input v-model="catalogResource" clearable placeholder="资源" />
      <el-input v-model="catalogAction" clearable placeholder="动作" />
      <el-select v-model="catalogStatus" clearable placeholder="绑定状态" style="width: 140px">
        <el-option label="已绑定" value="bound" />
        <el-option label="未绑定" value="unbound" />
      </el-select>
    </div>
    <div class="page-tip" style="margin: 12px 0">
      目录由路由声明与按钮菜单实时合并。未绑定路由权限不会自动创建按钮，可在这里直接新建并绑定。
    </div>
    <el-table v-loading="catalogLoading" :data="filteredCatalog" size="small" border>
      <el-table-column prop="code" label="权限码" min-width="170">
        <template #default="{ row }: any">
          <el-tag :type="row.source === 'frontend' ? 'info' : 'warning'" size="small">{{ sourceLabel(row.source) }}</el-tag>
          <div style="margin-top: 6px"><code>{{ row.code }}</code></div>
        </template>
      </el-table-column>
      <el-table-column label="关联接口" min-width="260">
        <template #default="{ row }: any">
          <div v-if="!row.routes.length" class="muted">仅前端按钮</div>
          <div v-for="route in row.routes" :key="`${route.method}-${route.path}`" class="catalog-route">
            <el-tag size="small">{{ route.method }}</el-tag>
            <code>{{ route.path }}</code>
            <span v-if="route.summary">{{ route.summary }}</span>
            <span class="muted">{{ route.handler }}</span>
          </div>
        </template>
      </el-table-column>
      <el-table-column label="绑定按钮" min-width="180">
        <template #default="{ row }: any">
          <div v-if="!row.menu_bindings.length">未绑定</div>
          <div v-for="binding in row.menu_bindings" :key="binding.id">
            {{ binding.name }}
            <span v-if="binding.parent_name" class="muted">· {{ binding.parent_name }}</span>
          </div>
        </template>
      </el-table-column>
      <el-table-column label="状态" width="90">
        <template #default="{ row }: any">
          <el-tag :type="row.status === 'bound' ? 'success' : 'danger'" size="small">
            {{ row.status === 'bound' ? '已绑定' : '未绑定' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="150">
        <template #default="{ row }: any">
          <el-button v-if="row.menu_bindings.length" link type="primary" @click="locateBinding(row.menu_bindings[0].id)">定位按钮</el-button>
          <el-button v-else link type="primary" @click="bindPermission(row)">新建按钮并绑定</el-button>
        </template>
      </el-table-column>
    </el-table>
    <el-empty v-if="!catalogLoading && !filteredCatalog.length" description="没有匹配的权限" :image-size="80" />
  </el-drawer>

  <ResizableDialog v-model="dialogVisible" :title="editingId ? '编辑菜单' : '新建菜单'" width="520px" @closed="onDialogClosed">
    <el-form ref="formRef" :model="form" :rules="rules" label-width="90px">
      <el-form-item label="类型">
        <el-select v-model="form.menu_type" style="width: 100%" @change="normalizeParent">
          <el-option label="目录" value="dir" />
          <el-option label="菜单" value="menu" />
          <el-option label="按钮" value="button" />
        </el-select>
      </el-form-item>
      <el-form-item label="上级菜单">
        <TreeSelect
          v-model="form.parent_id"
          :fetch="fetchParentTree"
          node-key="id"
          :props="{ label: 'name', children: 'children', disabled: 'parentDisabled', value: 'id' }"
          check-strictly
          filterable
          clearable
          default-expand-all
          :render-after-expand="false"
          placeholder="不选则为顶级菜单"
          style="width: 100%"
        />
      </el-form-item>
      <el-form-item label="菜单名称" prop="name">
        <el-input v-model="form.name" placeholder="例如：用户管理" />
      </el-form-item>
      <el-form-item label="菜单编码" prop="code">
        <el-input v-model="form.code" placeholder="例如：platform_users" />
      </el-form-item>
      <el-form-item v-if="form.menu_type !== 'button'" label="路由路径">
        <el-input v-model="form.path" placeholder="例如：/users" />
      </el-form-item>
      <el-form-item v-if="form.menu_type !== 'button'" label="图标">
        <el-input v-model="form.icon" placeholder="Element Plus 图标名，例如 User" />
      </el-form-item>
      <el-form-item v-if="form.menu_type === 'button'" label="权限标识">
        <el-select
          v-model="form.perm_code"
          filterable
          allow-create
          clearable
          default-first-option
          placeholder="搜索或输入，例如：user:read"
          style="width: 100%"
        >
          <el-option
            v-for="item in permissionOptions"
            :key="item.code"
            :value="item.code"
            :label="permissionOptionLabel(item)"
          >
            <div>{{ item.code }}</div>
            <div class="muted">{{ permissionOptionDescription(item) }}</div>
          </el-option>
        </el-select>
        <div v-if="form.perm_code" class="page-tip">
          <template v-if="selectedPermission">
            已选择{{ sourceLabel(selectedPermission.source) }}权限。
            <span v-if="selectedPermission.routes.length">{{ permissionOptionDescription(selectedPermission) }}</span>
          </template>
          <template v-else>目录未收录该权限码，将保存为“仅前端”按钮权限。</template>
        </div>
      </el-form-item>
      <el-form-item label="排序">
        <el-input-number v-model="form.sort" :min="0" :max="9999" />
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
import {
  createMenu,
  deleteMenu,
  getMenus,
  getPermissionCatalog,
  updateMenu
} from '../../../api'
import type { MenuNode, MenuPayload, PermissionCatalogItem } from '../../../types/api'
import { t } from '@shared/i18n'
import { FILTER_OPTIONS } from '@shared/constants/filter-options'

const tableRef = ref()
const menus = ref<MenuNode[]>([])
const catalog = ref<PermissionCatalogItem[]>([])
const catalogVisible = ref(false)
const catalogLoading = ref(false)
const catalogKeyword = ref('')
const catalogResource = ref('')
const catalogAction = ref('')
const catalogStatus = ref('')
const saving = ref(false)
const dialogVisible = ref(false)
const editingId = ref<any>(null)
const formRef = ref()
const form = reactive({
  parent_id: null as string | null,
  name: '',
  code: '',
  menu_type: 'menu',
  perm_code: '',
  path: '',
  icon: '',
  sort: 0
})

const columns = [
  { prop: 'name', label: '菜单名称', minWidth: 200, slot: 'name' },
  { prop: 'menu_type', filterOptions: FILTER_OPTIONS.menuType, label: '类型', width: 90, slot: 'menu_type' },
  { prop: 'code', label: '菜单编码', minWidth: 160 },
  { prop: 'perm_code', label: '权限标识', minWidth: 150, formatter: (row: any) => row.perm_code || '-' },
  { prop: 'path', label: '路由路径', minWidth: 150, formatter: (row: any) => row.path || '-' },
  { prop: 'sort', label: '排序', width: 80 },
  { prop: 'actions', label: '操作', width: 150, action: true }
]

const typeLabel = (value?: string) =>
  value === 'button' ? t('status.button') : value === 'dir' ? t('status.directory') : t('status.menu')
const typeTag = (t?: string) =>
  t === 'button' ? 'warning' : t === 'dir' ? 'info' : 'success'

const rules = {
  name: [{ required: true, message: '请输入菜单名称', trigger: 'blur' }],
  code: [{ required: true, message: '请输入菜单编码', trigger: 'blur' }]
}

// 扁平列表转树，供表格树形展示
const tree = computed(() => {
  const byId = new Map<string, any>()
  menus.value.forEach((m) => byId.set(m.id, { ...m, children: [] }))
  const roots: any[] = []
  byId.forEach((node) => {
    const parent = node.parent_id ? byId.get(node.parent_id) : null
    if (parent) parent.children.push(node)
    else roots.push(node)
  })
  return roots
})

// 上级菜单候选：排除自己及后代；按钮的上级只能是同 scope 的页面菜单
const parentOptions = computed(() => {
  const byId = new Map(menus.value.map((menu) => [menu.id, menu]))
  const isDescendant = (candidate: MenuNode): boolean => {
    let parentId = candidate.parent_id
    while (parentId) {
      if (parentId === editingId.value) return true
      parentId = byId.get(parentId)?.parent_id || null
    }
    return false
  }
  return menus.value.filter((menu) => {
    if (menu.id === editingId.value || menu.scope !== 'platform' || isDescendant(menu)) return false
    if (form.menu_type === 'button') return menu.menu_type === 'menu'
    return menu.menu_type !== 'button'
  })
})

function buildParentTree(nodes: MenuNode[]): any[] {
  const allowed = new Set(parentOptions.value.map((menu) => menu.id))
  const prune = (items: MenuNode[]): any[] => items.flatMap((node) => {
    const children = prune(node.children ?? [])
    const selectable = allowed.has(node.id)
    if (!selectable && !children.length) return []
    return [{ ...node, parentDisabled: !selectable, children }]
  })
  // 保留完整层级；按钮只能挂在页面菜单下，目录节点保留但禁用。
  return prune(nodes)
}

/** shared TreeSelect 每次展开时重新取菜单，上级候选不会停留在缓存树。 */
async function fetchParentTree() {
  await loadMenus()
  return buildParentTree(tree.value)
}

function normalizeParent() {
  if (form.parent_id && !parentOptions.value.some((menu) => menu.id === form.parent_id)) {
    form.parent_id = null
  }
}

const permissionOptions = computed(() => catalog.value)
const selectedPermission = computed(() =>
  catalog.value.find((item) => item.code === form.perm_code)
)
const filteredCatalog = computed(() => {
  const keyword = catalogKeyword.value.trim().toLowerCase()
  const resource = catalogResource.value.trim().toLowerCase()
  const action = catalogAction.value.trim().toLowerCase()
  return catalog.value.filter((item) => {
    if (resource && !item.resource.toLowerCase().includes(resource)) return false
    if (action && !item.action.toLowerCase().includes(action)) return false
    if (catalogStatus.value && item.status !== catalogStatus.value) return false
    if (!keyword) return true
    const searchable = [
      item.code,
      item.resource,
      item.action,
      ...item.routes.flatMap((route) => [route.path, route.handler, route.summary || '']),
      ...item.menu_bindings.flatMap((binding) => [binding.name, binding.parent_name || ''])
    ].join(' ').toLowerCase()
    return searchable.includes(keyword)
  })
})

async function loadMenus(q?: any) {
  try {
    menus.value = await getMenus(q)
  } catch {
    // 拦截器已提示
  }
  return menus.value
}

async function fetchMenus(q?: any) {
  await loadMenus(q)
  return tree.value
}

async function loadPermissionCatalog() {
  if (catalogLoading.value) return
  catalogLoading.value = true
  try {
    catalog.value = await getPermissionCatalog()
  } catch {
    // 拦截器已提示
  } finally {
    catalogLoading.value = false
  }
}

async function ensurePermissionCatalog() {
  if (!catalog.value.length) await loadPermissionCatalog()
}

async function openPermissionCatalog() {
  catalogVisible.value = true
  await loadPermissionCatalog()
}

function sourceLabel(source: PermissionCatalogItem['source']) {
  return source === 'both' ? '路由与前端' : source === 'route' ? '路由' : '仅前端'
}

function permissionOptionLabel(item: PermissionCatalogItem) {
  const route = item.routes[0]
  return route ? `${item.code} · ${route.summary || route.handler} · ${route.method} ${route.path}` : `${item.code} · 仅前端`
}

function permissionOptionDescription(item: PermissionCatalogItem) {
  const routes = item.routes.slice(0, 2).map((route) => `${route.method} ${route.path}`).join('、')
  if (!routes) return '仅前端按钮'
  return `${routes}${item.routes.length > 2 ? ` 等 ${item.routes.length} 个接口` : ''}`
}

function uniqueMenuCode(base: string) {
  let code = base
  let suffix = 2
  while (menus.value.some((menu) => menu.code === code)) code = `${base}_${suffix++}`
  return code
}

function resetForm() {
  form.parent_id = null
  form.name = ''
  form.code = ''
  form.menu_type = 'menu'
  form.perm_code = ''
  form.path = ''
  form.icon = ''
  form.sort = 0
}

/** 关闭弹窗即丢弃未保存的编辑，下次打开从行数据重建，避免失败值残留。 */
function onDialogClosed() {
  resetForm()
  editingId.value = null
  formRef.value?.clearValidate()
}

async function openCreate(bindCode = '') {
  await ensurePermissionCatalog()
  editingId.value = null
  resetForm()
  if (bindCode) {
    const item = catalog.value.find((permission) => permission.code === bindCode)
    form.menu_type = 'button'
    form.perm_code = bindCode
    form.parent_id = menus.value.find((menu) => menu.scope === 'platform' && menu.menu_type === 'menu')?.id || null
    form.name = item?.routes.find((route) => route.summary)?.summary || item?.action || '按钮'
    form.code = uniqueMenuCode(bindCode.replace(':', '_'))
  }
  dialogVisible.value = true
  if (bindCode && !form.parent_id) ElMessage.warning('请先选择该权限所属的页面菜单')
}

async function bindPermission(item: PermissionCatalogItem) {
  catalogVisible.value = false
  await openCreate(item.code)
}

async function locateBinding(id: string) {
  const menu = menus.value.find((item) => item.id === id)
  catalogVisible.value = false
  if (menu) await openEdit(menu)
  else ElMessage.warning('按钮已被删除，请刷新菜单列表')
}

async function openEdit(row: any) {
  await ensurePermissionCatalog()
  editingId.value = row.id
  resetForm()
  form.parent_id = row.parent_id || null
  form.name = row.name
  form.code = row.code
  form.menu_type = row.menu_type || 'menu'
  form.perm_code = row.perm_code || ''
  form.path = row.path || ''
  form.icon = row.icon || ''
  form.sort = row.sort || 0
  dialogVisible.value = true
}

async function save() {
  await formRef.value.validate()
  if (form.menu_type === 'button') {
    const code = form.perm_code.trim()
    if (!code) {
      ElMessage.error('按钮菜单必须填写权限标识')
      return
    }
    if (code.length > 100 || !/^[a-z0-9_]+:[a-z0-9_]+$/.test(code)) {
      ElMessage.error('权限标识格式应为 resource:action，仅使用小写字母、数字和下划线')
      return
    }
    const parent = menus.value.find((menu) => menu.id === form.parent_id)
    if (!parent || parent.menu_type !== 'menu' || parent.scope !== 'platform') {
      ElMessage.error('按钮必须挂在同归属的页面菜单下')
      return
    }
  }
  saving.value = true
  try {
    const payload: MenuPayload = {
      scope: 'platform',
      parent_id: form.parent_id || null,
      name: form.name,
      code: form.code,
      menu_type: form.menu_type,
      perm_code: form.menu_type === 'button' ? form.perm_code.trim() : '',
      path: form.path,
      icon: form.icon,
      sort: form.sort
    }
    if (editingId.value) {
      await updateMenu(editingId.value, payload)
      ElMessage.success('已更新')
    } else {
      await createMenu(payload)
      ElMessage.success('已创建')
    }
    dialogVisible.value = false
    await loadPermissionCatalog()
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  } finally {
    saving.value = false
  }
}

async function remove(row: any) {
  try {
    await ElMessageBox.confirm(`确认删除菜单「${row.name}」？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  try {
    await deleteMenu(row.id)
    ElMessage.success('已删除')
    await loadPermissionCatalog()
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  }
}
</script>

<style scoped>
.catalog-filters {
  display: grid;
  grid-template-columns: minmax(220px, 1fr) 120px 120px 140px;
  gap: 8px;
}
.catalog-route {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-bottom: 6px;
}
.muted {
  color: var(--el-text-color-secondary);
}
</style>
