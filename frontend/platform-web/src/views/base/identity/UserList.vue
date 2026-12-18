<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_users') }}</span>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchUsers"
      storage-key="platform.users"
      title="平台用户"
      io-base="/users"
      importable
      :groupable="true"
      :external-filters="customLeaves"
    >
      <template #toolbar>
        <el-button v-permission="'user:manage'" type="primary" :loading="loadingUserOrgs" @click="openCreate">
          <el-icon><Plus /></el-icon> {{ t('actions.createUser') }}
        </el-button>
      </template>
      <!-- 插槽自定义本页查询：邮箱 / 姓名 模糊匹配（多个条件） -->
      <template #search>
        <el-input
          v-model="draft.email"
          :placeholder="translateTableText('邮箱')"
          clearable
          style="width: 180px"
          @keyup.enter="doSearch"
          @clear="doSearch"
        />
        <el-input
          v-model="draft.name"
          :placeholder="translateTableText('姓名')"
          clearable
          style="width: 140px"
          @keyup.enter="doSearch"
          @clear="doSearch"
        />
        <el-button type="primary" @click="doSearch">
          <el-icon><Search /></el-icon> {{ t('common.query') }}
        </el-button>
        <el-button @click="doReset">{{ t('common.reset') }}</el-button>
      </template>
      <template #cell-name="{ row }: any">{{ row.name || '-' }}</template>
      <template #cell-org_name="{ row }: any">{{ row.org_name || t('status.unassigned') }}</template>
      <template #cell-email="{ row }: any">{{ row.email || '-' }}</template>
      <template #cell-miniapp_openid="{ row }: any">
        <span v-if="row.miniapp_openid" :title="row.miniapp_openid" class="openid-cell">{{ row.miniapp_openid }}</span>
        <span v-else class="muted">未绑定</span>
      </template>
      <template #cell-roles="{ row }: any">
        <el-tag v-for="r in row.role_names" :key="r" size="small" class="tag">{{ r }}</el-tag>
        <span v-if="!row.role_names.length" class="muted">{{ t('status.unassigned') }}</span>
      </template>
      <template #cell-enabled="{ row }: any">
        <el-switch
          v-permission="'user:manage'"
          v-model="row.enabled"
          :loading="row._switching"
          :disabled="row.username === currentUsername"
          :active-text="t('common.enabled')"
          :inactive-text="t('common.disabled')"
          inline-prompt
          @change="(val: boolean) => toggleEnabled(row, val)"
        />
      </template>
      <template #cell-locked="{ row }: any">
        <el-tag :type="row.locked ? 'danger' : 'success'" size="small">
          {{ row.locked ? t('status.locked') : t('status.normal') }}
        </el-tag>
      </template>
      <template #actions="{ row }: any">
        <el-button v-permission="'user:manage'" link type="primary" @click="openEdit(row)">{{ t('common.edit') }}</el-button>
        <el-button v-permission="'user:manage'" link type="warning" @click="resetPwd(row)">{{ t('actions.resetPassword') }}</el-button>
        <el-button
          v-if="row.locked"
          v-permission="'user:manage'"
          link
          type="warning"
          @click="unlock(row)"
        >
          {{ t('actions.unlock') }}
        </el-button>
        <el-button v-permission="'user:manage'" link type="danger" @click="remove(row)">{{ t('common.delete') }}</el-button>
      </template>
    </DataTable>
  </el-card>

  <ResizableDialog v-model="dialogVisible" :title="editingId ? '编辑用户' : '新建用户'" width="520px" @closed="onDialogClosed">
    <el-form ref="formRef" :model="form" :rules="rules" label-width="90px">
      <el-form-item label="用户名" prop="username">
        <el-input v-model="form.username" maxlength="50" show-word-limit placeholder="必填，用于登录" />
      </el-form-item>
      <el-form-item label="邮箱" prop="email">
        <el-input v-model="form.email" maxlength="255" show-word-limit placeholder="可选" />
      </el-form-item>
      <el-form-item label="手机号" prop="phone">
        <el-input v-model="form.phone" maxlength="20" show-word-limit placeholder="可选，可用于登录" />
      </el-form-item>
      <el-form-item label="小程序OpenID" label-width="110px">
        <el-input
          v-model="form.miniapp_openid"
          maxlength="64"
          show-word-limit
          placeholder="可选，微信小程序 openid，用于订阅消息定向推送"
        />
      </el-form-item>
      <el-form-item label="姓名" prop="name">
        <el-input v-model="form.name" maxlength="50" show-word-limit placeholder="可选" />
      </el-form-item>
      <el-form-item label="工号" prop="work_number">
        <el-input v-model="form.work_number" maxlength="30" show-word-limit placeholder="可选" />
      </el-form-item>
      <el-form-item label="密码" prop="password">
        <el-input
          v-model="form.password"
          type="password"
          show-password
          maxlength="255"
          show-word-limit
          :placeholder="editingId ? '留空则不修改' : '6～255 位'"
        />
      </el-form-item>
      <el-form-item label="部门" prop="org_id" :required="!editingId">
        <TreeSelect
          v-model="form.org_id"
          :fetch="fetchOrgTreeOptions"
          node-key="id"
          :clearable="!!editingId"
          check-strictly
          default-expand-all
          :render-after-expand="false"
          :props="{ label: 'label', children: 'children', value: 'id', disabled: 'disabled' }"
          placeholder="选择所属部门"
          style="width: 100%"
        />
      </el-form-item>
      <el-form-item label="状态">
        <el-switch
          v-model="form.enabled"
          :disabled="form.username === currentUsername"
          :active-text="t('common.enabled')"
          :inactive-text="t('common.disabled')"
          inline-prompt
        />
      </el-form-item>
      <el-form-item label="角色">
        <!-- shared Select 在每次展开时重新取数，新建角色后无需刷新页面即可见 -->
        <Select
          ref="roleSelectRef"
          v-model="form.role_ids"
          multiple
          collapse-tags
          filterable
          clearable
          placeholder="选择角色"
          :fetch="fetchRoleOptions"
          style="width: 100%"
        />
      </el-form-item>
    </el-form>
    <template #footer>
      <el-button @click="dialogVisible = false">取消</el-button>
      <el-button type="primary" :loading="saving" @click="save">保存</el-button>
    </template>
  </ResizableDialog>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import Select from '@shared/components/Select.vue'
import TreeSelect from '@shared/components/TreeSelect.vue'
import { createUser, deleteUser, getAssignableOrgs, getOrgs, getMe, getRoles, getUsers, updateUser, resetUserPassword, unlockUser } from '../../../api'
import type { Org, Role } from '../../../types/api'
import type { TableColumn } from '@shared/types/table'
import { t, translateTableText } from '@shared/i18n'
import { getUser, setUser } from '../../../store/auth'

const tableRef = ref()
const orgs = ref<Org[]>([])
const assignableOrgs = ref<Org[]>([])
const currentOrgId = ref(getUser()?.org_id || '')
const loadingUserOrgs = ref(true)
const saving = ref(false)
const dialogVisible = ref(false)
const editingId = ref<any>(null)
const currentUsername = getUser()?.username || ''
const formRef = ref()
const roleSelectRef = ref()
const form = reactive({ email: '', username: '', phone: '', miniapp_openid: '', name: '', work_number: '', password: '', org_id: '', role_ids: [] as string[], enabled: true })

const columns: TableColumn[] = [
  { prop: 'username', label: '用户名', minWidth: 140 },
  { prop: 'email', label: '邮箱', minWidth: 210, slot: 'email' },
  { prop: 'phone', label: '手机号', minWidth: 130 },
  { prop: 'miniapp_openid', label: '小程序OpenID', minWidth: 180, slot: 'miniapp_openid' },
  { prop: 'name', label: '姓名', minWidth: 120, slot: 'name' },
  { prop: 'work_number', label: '工号', minWidth: 100 },
  { prop: 'org_name', label: '部门', minWidth: 140, slot: 'org_name', filterable: false, sortable: false },
  { prop: 'role_names', label: '角色', minWidth: 220, slot: 'roles', filterable: false, sortable: false },
  { prop: 'locked', label: '登录状态', width: 100, slot: 'locked', filterable: false, sortable: false },
  { prop: 'enabled', label: '状态', width: 120, slot: 'enabled', filterType: 'bool' },
  { prop: 'created_at', label: '创建时间', minWidth: 180, filterType: 'date' },
  { prop: 'actions', label: '操作', width: 280, action: true }
]

const rules = {
  username: [{ required: true, message: '请输入用户名', trigger: 'blur' }],
  org_id: [
    {
      validator: (_rule: any, value: any, callback: any) => {
        if (!editingId.value && !value) return callback(new Error('请选择部门'))
        callback()
      },
      trigger: 'change'
    }
  ],
  email: [
    {
      validator: (_rule: any, value: any, callback: any) => {
        if (!value) return callback()
        const ok = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)
        callback(ok ? undefined : new Error('邮箱格式不正确'))
      },
      trigger: 'blur'
    }
  ],
  password: [
    {
      validator: (_rule: any, value: any, callback: any) => {
        if (!editingId.value && !value) return callback(new Error('请输入密码'))
        if (value && value.length < 6) return callback(new Error('密码至少 6 位'))
        if (value && value.length > 255) return callback(new Error('密码最多 255 位'))
        callback()
      },
      trigger: 'blur'
    }
  ]
}

const fetchUsers = (q: any) => getUsers(q)

type OrgTreeNode = Org & {
  label: string
  disabled: boolean
  children?: OrgTreeNode[]
}

function buildOrgTree(items: Org[], selectedId: string): OrgTreeNode[] {
  const byId = new Map(items.map((item) => [String(item.id), { ...item, id: String(item.id) }]))
  const visibleIds = new Set<string>()
  const includeWithAncestors = (id: string) => {
    let currentId: string | undefined = String(id)
    while (currentId && !visibleIds.has(currentId)) {
      const current = byId.get(currentId)
      if (!current) break
      visibleIds.add(currentId)
      currentId = current.parent_id ? String(current.parent_id) : undefined
    }
  }

  items.forEach((item) => {
    if (item.enabled !== false || String(item.id) === selectedId) includeWithAncestors(String(item.id))
  })

  const nodes = new Map<string, OrgTreeNode>()
  items.forEach((item) => {
    const key = String(item.id)
    if (!visibleIds.has(key)) return
    nodes.set(key, {
      ...item,
      id: key,
      label: item.enabled === false ? `${item.name}（已停用）` : item.name,
      disabled: item.enabled === false,
      children: []
    })
  })

  const roots: OrgTreeNode[] = []
  nodes.forEach((node) => {
    const parent = node.parent_id ? nodes.get(String(node.parent_id)) : undefined
    if (parent) parent.children!.push(node)
    else roots.push(node)
  })
  return roots
}

/** shared TreeSelect 每次展开时调用：编辑用全量部门回显，新增只给当前账号可分配部门。 */
async function fetchOrgTreeOptions() {
  if (editingId.value) {
    await loadOrgList()
    return buildOrgTree(orgs.value, form.org_id)
  }
  await loadUserOrgContext()
  return buildOrgTree(assignableOrgs.value, form.org_id)
}

/** shared Select 的远程取数：每次展开下拉都会调用，角色列表始终取最新数据。 */
async function fetchRoleOptions() {
  const page = await getRoles({ page: 1, pageSize: 1000, all: true })
  return page.items.map((role: Role) => {
    const value = String(role.id)
    return {
      label: role.enabled === false ? `${role.name}（已停用）` : role.name,
      value,
      disabled: role.enabled === false && !form.role_ids.includes(value)
    }
  })
}

/* ---- 插槽自定义查询：draft 为输入草稿，search 为已提交条件 ---- */
const draft = reactive({ email: '', name: '' })
const search = reactive({ email: '', name: '' })

// 将已提交条件组装为后端 DynamicFilterInfo 叶子（{ Field, Operator, Value }），
// 经 :external-filters 注入 DataTable，与内置过滤器 AND 合并（email / name 均在实体白名单内）。
const customLeaves = computed(() => {
  const leaves: Array<{ Field: string; Operator: string; Value: string }> = []
  if (search.email.trim()) leaves.push({ Field: 'email', Operator: 'Contains', Value: search.email.trim() })
  if (search.name.trim()) leaves.push({ Field: 'name', Operator: 'Contains', Value: search.name.trim() })
  return leaves
})

const doSearch = () => {
  search.email = draft.email
  search.name = draft.name
}
const doReset = () => {
  draft.email = ''
  draft.name = ''
  search.email = ''
  search.name = ''
}

/** 每次新增用户前刷新当前账号部门与可分配部门，避免页面缓存后看不到新部门。 */
async function loadUserOrgContext() {
  loadingUserOrgs.value = true
  await Promise.all([
    getMe()
      .then((current) => {
        setUser(current)
        currentOrgId.value = current.org_id ? String(current.org_id) : ''
      })
      .catch(() => {
        // 拦截器已提示
      }),
    getAssignableOrgs()
      .then((items) => {
        assignableOrgs.value = items.map((item) => ({ ...item, id: String(item.id) }))
      })
      .catch(() => {
        // 拦截器已提示
      })
  ])
  loadingUserOrgs.value = false
}

/** 部门列表用于编辑用户时回显所属部门，部门在别处新增后也要同步。 */
async function loadOrgList(): Promise<Org[]> {
  try {
    orgs.value = (await getOrgs()).map((item) => ({ ...item, id: String(item.id) }))
  } catch {
    // 拦截器已提示
  }
  return orgs.value
}

onMounted(async () => {
  await Promise.all([loadUserOrgContext(), loadOrgList()])
})

function resetForm() {
  form.email = ''
  form.username = ''
  form.phone = ''
  form.miniapp_openid = ''
  form.name = ''
  form.work_number = ''
  form.password = ''
  form.org_id = ''
  form.role_ids = []
  form.enabled = true
}

async function openCreate() {
  if (loadingUserOrgs.value) return
  await loadUserOrgContext()
  const enabledOrgs = assignableOrgs.value.filter((item) => item.enabled)
  const currentOrg = assignableOrgs.value.find((item) => item.id === currentOrgId.value)
  if (currentOrgId.value && !currentOrg) {
    ElMessage.warning('当前部门不可用，请先配置部门')
    return
  }
  if (currentOrg && !currentOrg.enabled) {
    ElMessage.warning('当前部门已停用，无法新增用户')
    return
  }
  if (!currentOrgId.value && !enabledOrgs.length) {
    ElMessage.warning('暂无可选部门，请先在部门管理中创建并启用部门')
    return
  }
  editingId.value = null
  resetForm()
  const firstRoot = enabledOrgs.find((item) => !item.parent_id) || enabledOrgs[0]
  form.org_id = currentOrgId.value || firstRoot?.id || ''
  dialogVisible.value = true
}

/** 关闭弹窗即丢弃本次未保存的编辑，下次打开一律从行数据重建。 */
function onDialogClosed() {
  resetForm()
  editingId.value = null
  formRef.value?.clearValidate()
}

async function openEdit(row: any) {
  editingId.value = row.id
  // 先回到空白态，避免上一次失败编辑残留的字段（尤其是密码/角色）被带进来。
  resetForm()
  form.email = row.email || ''
  form.username = row.username || ''
  form.work_number = row.work_number || ''
  form.phone = row.phone || ''
  form.miniapp_openid = row.miniapp_openid || ''
  form.name = row.name || ''
  form.password = ''
  form.org_id = row.org_id ? String(row.org_id) : ''
  form.role_ids = (row.role_ids || []).map(String)
  form.enabled = row.enabled
  // 部门树由 shared TreeSelect 在挂载和每次展开时自行取最新数据。
  dialogVisible.value = true
  // 先加载一次让已选角色回显；用户每次展开下拉时组件还会再拉最新数据。
  await nextTick()
  void roleSelectRef.value?.reload()
}

async function save() {
  await formRef.value.validate()
  saving.value = true
  try {
    const payload = {
      username: form.username,
      email: form.email || null,
      phone: form.phone || null,
      miniapp_openid: form.miniapp_openid.trim() || null,
      name: form.name || null,
      work_number: form.work_number || null,
      password: form.password || null,
      org_id: form.org_id || null,
      role_ids: form.role_ids,
      enabled: form.enabled
    }
    if (editingId.value) {
      await updateUser(editingId.value, payload)
      ElMessage.success('已更新')
    } else {
      await createUser(payload)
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
  if (row.username === currentUsername) {
    row.enabled = !value
    return
  }
  const action = value ? '启用' : '停用'
  row._switching = true
  try {
    await ElMessageBox.confirm(
      `确定要${action}用户「${row.username}」吗？${value ? '' : '停用后该用户将立即无法登录。'}`,
      '提示',
      { type: 'warning' }
    )
  } catch {
    row.enabled = !value
    row._switching = false
    return
  }
  try {
    await updateUser(row.id, {
      username: row.username,
      email: row.email || null,
      phone: row.phone || null,
      miniapp_openid: row.miniapp_openid || null,
      name: row.name || null,
      work_number: row.work_number || null,
      password: null,
      org_id: row.org_id || null,
      role_ids: row.role_ids || [],
      enabled: value
    })
    ElMessage.success(`已${action}用户`)
  } catch {
    row.enabled = !value
  } finally {
    row._switching = false
  }
}

async function remove(row: any) {
  try {
    await ElMessageBox.confirm(`确认删除用户「${row.username}」？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  try {
    await deleteUser(row.id)
    ElMessage.success('已删除')
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  }
}

async function unlock(row: any) {
  try {
    await ElMessageBox.confirm(
      `确认解锁用户「${row.username}」？解锁后可立即使用正确密码重新登录。`,
      '解锁用户',
      { type: 'warning' }
    )
  } catch {
    return
  }
  try {
    await unlockUser(row.id)
    ElMessage.success('已解锁，可立即重新登录')
    tableRef.value?.reload()
  } catch {
    // 拦截器已提示
  }
}


async function resetPwd(row: any) {
  let value = ''
  try {
    const res = await ElMessageBox.prompt(`为用户「${row.username}」设置新密码（6～255 位）`, '重置密码', {
      confirmButtonText: '确定',
      cancelButtonText: '取消',
      inputType: 'password',
      inputPlaceholder: '请输入新密码',
      inputValidator: (v: string) => {
        if (!v || v.length < 6) return '密码至少 6 位'
        if (v.length > 255) return '密码最多 255 位'
        return true
      }
    })
    value = res.value || ''
  } catch {
    return
  }
  if (!value) return
  try {
    await resetUserPassword(row.id, value)
    ElMessage.success('密码已重置')
  } catch {
    // 拦截器已提示
  }
}
</script>

<style scoped>
.openid-cell {
  display: inline-block;
  max-width: 170px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
  font-family: var(--el-font-family-mono, monospace);
  font-size: 12px;
}
</style>
