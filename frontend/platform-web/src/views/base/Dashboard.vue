<template>
  <div class="dashboard">
    <!-- Hero -->
    <section class="hero">
      <div class="hero-glow hero-glow-a"></div>
      <div class="hero-glow hero-glow-b"></div>
      <div class="hero-main">
        <div class="hero-eyebrow">{{ today }}</div>
        <h1 class="hero-title">{{ t('dashboard.greeting', { name: user?.name || user?.email || t('dashboard.admin') }) }}</h1>
        <p class="hero-desc">
          {{ t('dashboard.platformWelcome') }}
        </p>
        <div class="hero-actions">
          <el-button type="primary" class="hero-btn-primary" @click="go('/users')">
            {{ t('menus.platform_users') }}<el-icon class="btn-icon"><Right /></el-icon>
          </el-button>
        </div>
      </div>
      <div class="hero-metrics">
        <div class="hero-metric">
          <span class="metric-label">{{ t('dashboard.currentRole') }}</span>
          <span class="metric-value">{{ roleText }}</span>
        </div>
      </div>
    </section>

    <!-- 统计卡 -->
    <div class="stat-grid">
      <div v-for="item in stats" :key="item.label" class="stat-card">
        <div class="stat-icon" :style="{ background: item.bg, color: item.color }">
          <el-icon :size="24"><component :is="item.icon" /></el-icon>
        </div>
        <div class="stat-body">
          <div class="stat-value">{{ item.value }}</div>
          <div class="stat-label">{{ item.label }}</div>
        </div>
        <div class="stat-foot">{{ item.hint }}</div>
      </div>
    </div>

    <!-- 两栏 -->
    <div class="panel-grid">
      <el-card shadow="never" class="panel">
        <template #header>
          <div class="card-header">
            <span>{{ t('dashboard.shortcuts') }}</span>
            <span class="panel-sub">{{ t('dashboard.shortcutsHint') }}</span>
          </div>
        </template>
        <div class="entry-grid">
          <component
            :is="entry.blank ? 'a' : 'button'"
            v-for="entry in entries" :key="entry.path"
            class="entry" :class="{ 'entry-external': entry.blank }"
            :href="entry.blank ? router.resolve(entry.path).href : undefined"
            :target="entry.blank ? '_blank' : undefined"
            :rel="entry.blank ? 'noopener noreferrer' : undefined"
            :title="entry.blank ? `${entry.name}（点击在新标签页打开）` : entry.name"
            @click="entry.blank ? undefined : go(entry)"
          >
            <span class="entry-icon" :style="{ background: entry.bg, color: entry.color }">
              <el-icon :size="20"><component :is="entry.icon" /></el-icon>
            </span>
            <span class="entry-body">
              <span class="entry-name">{{ entry.name }}</span>
              <span class="entry-desc">{{ entry.desc }}</span>
            </span>
            <el-icon class="entry-arrow"><ArrowRight /></el-icon>
          </component>
        </div>
      </el-card>

      <el-card shadow="never" class="panel">
        <template #header>
          <div class="card-header">
            <span>{{ t('dashboard.overview') }}</span>
            <el-tag effect="light" round size="small">Platform</el-tag>
          </div>
        </template>
        <div class="overview">
          <div class="overview-row">
            <span class="ov-label">{{ t('dashboard.loginAccount') }}</span>
            <span class="ov-value">{{ user?.email || '-' }}</span>
          </div>
          <div class="overview-row">
            <span class="ov-label">{{ t('dashboard.currentRole') }}</span>
            <span class="ov-value">{{ roleText }}</span>
          </div>
          <div class="overview-row">
            <span class="ov-label">{{ t('dashboard.platformUsers') }}</span>
            <span class="ov-value">{{ stats[0]?.value ?? 0 }} 个</span>
          </div>
          <div class="overview-row">
            <span class="ov-label">{{ t('dashboard.roleCount') }}</span>
            <span class="ov-value">{{ stats[1]?.value ?? 0 }} 个</span>
          </div>
        </div>
        <div class="overview-tip">
          {{ t('dashboard.platformTip') }}
        </div>
      </el-card>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { getRoles, getUsers } from '../../api'
import { getUser } from '../../store/auth'
import type { User } from '../../types/api'
import { locale, t } from '@shared/i18n'

interface StatItem {
  label: string
  value: number
  icon: string
  color: string
  bg: string
  hint: string
}

interface EntryItem {
  name: string
  desc: string
  path: string
  icon: string
  color: string
  bg: string
  /** 独立全屏页：新标签页打开，不离开后台 */
  blank?: boolean
}

const router = useRouter()
const user = ref<User | null>(getUser())

const today = computed(() => new Date().toLocaleDateString(locale.value, {
  year: 'numeric',
  month: 'long',
  day: 'numeric',
  weekday: 'long'
}))

const stats = ref<StatItem[]>([
  { label: t('dashboard.platformUsers'), value: 0, icon: 'User', color: '#16a34a', bg: '#ecfdf5', hint: t('dashboard.loginAccounts') },
  { label: t('dashboard.roleCount'), value: 0, icon: 'Avatar', color: '#d97706', bg: '#fffbeb', hint: t('dashboard.permissionGroups') }
])

const entries: EntryItem[] = [
  { name: t('menus.platform_users'), desc: t('dashboard.usersDesc'), path: '/users', icon: 'User', color: '#16a34a', bg: '#ecfdf5' },
  { name: t('menus.platform_roles'), desc: t('dashboard.rolesDesc'), path: '/roles', icon: 'Avatar', color: '#d97706', bg: '#fffbeb' },
  { name: t('menus.platform_menus'), desc: t('dashboard.menusDesc'), path: '/menus', icon: 'Menu', color: '#7c3aed', bg: '#f5f3ff' }
]

const roleText = computed(() => {
  const roles = user.value?.roles
  return roles && roles.length ? roles.join(locale.value === 'en' ? ', ' : '、') : t('dashboard.noRoles')
})

function go(entry: EntryItem | string) {
  // 普通后台入口走路由跳转；blank 入口由模板渲染为 <a target="_blank"> 原生新标签打开
  router.push(typeof entry === 'string' ? entry : entry.path)
}

async function loadStats() {
  user.value = getUser()
  try {
    const [users, roles] = await Promise.all([
      getUsers({ page: 1, pageSize: 1 }),
      getRoles({ page: 1, pageSize: 1 })
    ])
    if (stats.value[0]) stats.value[0].value = users.total
    if (stats.value[1]) stats.value[1].value = roles.total
  } catch {
    // 拦截器已提示
  }
}

onMounted(loadStats)
onActivated(loadStats)
</script>

<style scoped>
.dashboard {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

/* ---------- Hero ---------- */
.hero {
  position: relative;
  overflow: hidden;
  border-radius: var(--radius-lg);
  padding: 34px 38px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 28px;
  background: var(--bg-surface);
  border: 1px solid var(--border-color);
  box-shadow: none;
}

.hero-glow {
  display: none;
}

.hero-glow-a {
  width: 320px;
  height: 320px;
  right: -60px;
  top: -140px;
  background: radial-gradient(circle, rgba(255, 255, 255, 0.22), transparent 66%);
}

.hero-glow-b {
  width: 260px;
  height: 260px;
  right: 160px;
  bottom: -170px;
  background: radial-gradient(circle, rgba(96, 165, 250, 0.5), transparent 68%);
}

.hero-main {
  position: relative;
  min-width: 0;
}

.hero-eyebrow {
  font-size: 12px;
  letter-spacing: 0.6px;
  color: var(--text-secondary);
}

.hero-title {
  margin: 10px 0 10px;
  font-size: 30px;
  line-height: 1.2;
  font-weight: 650;
  color: var(--text-primary);
  letter-spacing: 0.4px;
}

.hero-desc {
  margin: 0;
  max-width: 560px;
  font-size: 14px;
  line-height: 1.7;
  color: var(--text-regular);
}

.hero-actions {
  margin-top: 22px;
  display: flex;
  gap: 12px;
}

.hero-btn-primary,
.hero-btn-ghost {
  height: 40px;
  padding: 0 22px;
  border-radius: 10px;
  font-weight: 600;
}

.hero-btn-primary {
  border: none;
  background: var(--el-color-primary);
  color: #fff;
  box-shadow: none;
}

.hero-btn-primary:hover {
  background: var(--el-color-primary-light-3);
  color: #fff;
}

.hero-btn-ghost {
  background: var(--bg-subtle);
  border: 1px solid var(--border-color);
  color: var(--text-regular);
}

.hero-btn-ghost:hover {
  background: var(--menu-hover-bg);
  border-color: var(--text-tertiary);
  color: var(--text-primary);
}

.btn-icon {
  margin-left: 6px;
}

.hero-metrics {
  position: relative;
  display: flex;
  gap: 14px;
  flex-shrink: 0;
}

.hero-metric {
  min-width: 132px;
  padding: 16px 20px;
  border-radius: 14px;
  background: var(--bg-subtle);
  border: 1px solid var(--border-color);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.metric-label {
  font-size: 12px;
  color: var(--text-secondary);
}

.metric-value {
  font-size: 18px;
  font-weight: 650;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* ---------- 统计卡 ---------- */
.stat-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 20px;
}

.stat-card {
  position: relative;
  background: var(--bg-surface);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-lg);
  padding: 24px;
  box-shadow: var(--shadow-sm);
  transition: transform 0.2s, box-shadow 0.2s;
}

.stat-card:hover {
  transform: translateY(-3px);
  box-shadow: var(--shadow-md);
}

.stat-icon {
  width: 50px;
  height: 50px;
  border-radius: 14px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.stat-body {
  margin-top: 18px;
}

.stat-value {
  font-size: 34px;
  font-weight: 700;
  line-height: 1.05;
  color: var(--text-primary);
  letter-spacing: -0.5px;
}

.stat-label {
  margin-top: 6px;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-regular);
}

.stat-foot {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px dashed var(--border-color);
  font-size: 12px;
  color: var(--text-secondary);
}

/* ---------- 两栏 ---------- */
.panel-grid {
  display: grid;
  grid-template-columns: 1.5fr 1fr;
  gap: 20px;
}

.panel {
  border-radius: var(--radius-lg);
}

.panel :deep(.el-card__body) {
  padding: 20px 24px 24px;
}

.panel-sub {
  font-size: 12px;
  color: var(--text-secondary);
  font-weight: 400;
}

.entry-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.entry {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 14px 16px;
  border-radius: 12px;
  border: 1px solid var(--border-color);
  background: var(--bg-subtle);
  cursor: pointer;
  text-align: left;
  transition: all 0.2s;
  font-family: inherit;
  text-decoration: none;
  color: inherit;
}

.entry:hover {
  background: var(--el-fill-color-light);
  border-color: var(--brand-600);
  box-shadow: var(--shadow-sm);
  transform: translateY(-2px);
}

.entry-icon {
  width: 42px;
  height: 42px;
  border-radius: 12px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.entry-body {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  flex: 1;
}

.entry-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.entry-desc {
  font-size: 12px;
  color: var(--text-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.entry-arrow {
  color: #c2cee0;
  font-size: 14px;
  flex-shrink: 0;
}

.entry:hover .entry-arrow {
  color: var(--brand-600);
}

.overview {
  display: flex;
  flex-direction: column;
}

.overview-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 13px 0;
  border-bottom: 1px dashed var(--border-color);
}

.overview-row:last-child {
  border-bottom: none;
}

.ov-label {
  font-size: 13px;
  color: var(--text-secondary);
}

.ov-value {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  max-width: 60%;
  text-align: right;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.overview-tip {
  margin-top: 16px;
  padding: 12px 14px;
  border-radius: 10px;
  background: var(--brand-50);
  color: var(--brand-600);
  font-size: 12px;
  line-height: 1.6;
}

@media (max-width: 1280px) {
  .hero {
    flex-wrap: wrap;
  }

  .hero-metrics {
    width: 100%;
  }

  .hero-metric {
    flex: 1;
  }
}

@media (max-width: 1100px) {
  .stat-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .panel-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 720px) {
  .hero {
    padding: 26px 22px;
  }

  .hero-title {
    font-size: 24px;
  }

  .stat-grid,
  .entry-grid {
    grid-template-columns: 1fr;
  }
}
</style>
