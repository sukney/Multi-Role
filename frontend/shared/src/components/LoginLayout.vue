<template>
  <div class="login-page" :class="{ 'is-light': !isDark, 'is-dark': isDark }">
    <div class="mobile-login-header">
      <div class="mobile-brand">
        <span class="mobile-brand-logo">
          <el-icon :size="21"><component :is="logoIcon || 'Monitor'" /></el-icon>
        </span>
        <span class="mobile-brand-name">{{ appName }}</span>
      </div>
      <div class="mobile-actions">
        <button type="button" class="theme-switch" :aria-label="isDark ? t('layout.switchToLight') : t('layout.switchToDark')" @click="toggleTheme">
          <span class="theme-option" :class="{ active: !isDark }"><el-icon :size="15"><Sunny /></el-icon></span>
          <span class="theme-option" :class="{ active: isDark }"><el-icon :size="15"><Moon /></el-icon></span>
        </button>
        <LanguageSwitch compact />
      </div>
    </div>

    <div class="login-shell">
      <aside class="brand-panel">
        <svg class="brand-curve" viewBox="0 0 600 900" preserveAspectRatio="none" aria-hidden="true">
          <path d="M600 0 C360 170 540 610 292 900 L600 900 Z" fill="var(--bg-surface)" />
        </svg>
        <span class="brand-grid" aria-hidden="true"></span>
        <span class="brand-orb brand-orb-one" aria-hidden="true"></span>
        <span class="brand-orb brand-orb-two" aria-hidden="true"></span>

        <div class="brand-top">
          <div class="brand-logo">
            <el-icon :size="24"><component :is="logoIcon || 'Monitor'" /></el-icon>
          </div>
          <div class="brand-name">
            <strong>{{ appName }}</strong>
            <span>{{ subtitle }}</span>
          </div>
        </div>

        <div class="brand-content">
          <div class="brand-copy">
            <h1>{{ headline }}</h1>
            <p>{{ description }}</p>
          </div>

          <svg class="login-illustration" viewBox="0 0 520 360" role="img" :aria-label="headline">
            <defs>
              <linearGradient id="monitorBody" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stop-color="#ffffff" stop-opacity="0.96" />
                <stop offset="1" stop-color="#dbeafe" stop-opacity="0.9" />
              </linearGradient>
              <linearGradient id="screenBg" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stop-color="#eff6ff" />
                <stop offset="1" stop-color="#dbeafe" />
              </linearGradient>
              <linearGradient id="plantGradient" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stop-color="#86efac" />
                <stop offset="1" stop-color="#22c55e" />
              </linearGradient>
              <filter id="illustrationShadow" x="-30%" y="-30%" width="160%" height="180%">
                <feDropShadow dx="0" dy="18" stdDeviation="18" flood-color="#0b3b91" flood-opacity="0.24" />
              </filter>
            </defs>

            <ellipse cx="270" cy="318" rx="206" ry="22" fill="#0b3b91" opacity="0.2" />

            <g filter="url(#illustrationShadow)">
              <rect x="112" y="54" width="296" height="196" rx="18" fill="url(#monitorBody)" />
              <rect x="124" y="66" width="272" height="160" rx="10" fill="url(#screenBg)" />
              <rect x="124" y="66" width="272" height="24" rx="10" fill="#bfdbfe" />
              <circle cx="139" cy="78" r="4" fill="#60a5fa" />
              <circle cx="152" cy="78" r="4" fill="#93c5fd" />
              <circle cx="165" cy="78" r="4" fill="#dbeafe" />

              <rect x="140" y="104" width="58" height="106" rx="8" fill="#ffffff" opacity="0.9" />
              <rect x="150" y="117" width="38" height="6" rx="3" fill="#93c5fd" />
              <rect x="150" y="132" width="30" height="5" rx="2.5" fill="#dbeafe" />
              <rect x="150" y="145" width="34" height="5" rx="2.5" fill="#dbeafe" />
              <rect x="150" y="158" width="26" height="5" rx="2.5" fill="#dbeafe" />

              <rect x="210" y="104" width="170" height="48" rx="8" fill="#ffffff" opacity="0.94" />
              <rect x="222" y="116" width="72" height="7" rx="3.5" fill="#60a5fa" />
              <rect x="222" y="131" width="118" height="5" rx="2.5" fill="#dbeafe" />
              <rect x="210" y="162" width="78" height="48" rx="8" fill="#ffffff" opacity="0.94" />
              <rect x="298" y="162" width="82" height="48" rx="8" fill="#ffffff" opacity="0.94" />
              <rect x="222" y="177" width="34" height="6" rx="3" fill="#93c5fd" />
              <rect x="310" y="177" width="38" height="6" rx="3" fill="#a5b4fc" />
              <rect x="222" y="192" width="48" height="5" rx="2.5" fill="#dbeafe" />
              <rect x="310" y="192" width="52" height="5" rx="2.5" fill="#dbeafe" />

              <path d="M244 250h32l8 30h-48z" fill="#bfdbfe" />
              <rect x="206" y="278" width="108" height="10" rx="5" fill="#ffffff" opacity="0.94" />
            </g>

            <g>
              <path d="M86 276h148l-12 32H98z" fill="#ffffff" opacity="0.95" />
              <rect x="98" y="308" width="10" height="18" rx="4" fill="#bfdbfe" />
              <rect x="212" y="308" width="10" height="18" rx="4" fill="#bfdbfe" />

              <path d="M128 274v-42" stroke="#15803d" stroke-width="5" stroke-linecap="round" />
              <path d="M128 246c-24 2-38-10-40-28 22-2 38 8 40 28Z" fill="url(#plantGradient)" />
              <path d="M129 233c-2-24 10-39 30-42 3 22-8 38-30 42Z" fill="#4ade80" />
              <path d="M130 261c22 1 36-9 39-27-21-3-37 7-39 27Z" fill="#22c55e" />
              <path d="M111 268h36l-5 34h-26z" fill="#93c5fd" />
              <rect x="108" y="264" width="42" height="8" rx="4" fill="#60a5fa" />

              <rect x="391" y="238" width="34" height="54" rx="7" fill="#ffffff" opacity="0.94" />
              <rect x="397" y="224" width="6" height="24" rx="3" fill="#fbbf24" />
              <rect x="407" y="218" width="6" height="30" rx="3" fill="#60a5fa" />
              <rect x="417" y="228" width="6" height="20" rx="3" fill="#f472b6" />
            </g>

            <g fill="#ffffff" opacity="0.72">
              <circle cx="72" cy="122" r="5" />
              <circle cx="446" cy="112" r="7" />
              <circle cx="454" cy="292" r="4" />
              <path d="m70 206 4-10 4 10 10 4-10 4-4 10-4-10-10-4z" />
              <path d="m438 178 3-8 3 8 8 3-8 3-3 8-3-8-8-3z" />
            </g>
          </svg>

          <ul v-if="points.length" class="brand-points">
            <li v-for="point in points" :key="point">
              <span class="point-dot"></span>
              {{ point }}
            </li>
          </ul>
        </div>

        <div class="brand-footer">{{ footer }}</div>
      </aside>

      <section class="form-panel">
        <div class="login-toolbar">
          <LanguageSwitch />
          <button type="button" class="theme-switch" :aria-label="isDark ? t('layout.switchToLight') : t('layout.switchToDark')" @click="toggleTheme">
            <span class="theme-option" :class="{ active: !isDark }"><el-icon :size="15"><Sunny /></el-icon></span>
            <span class="theme-option" :class="{ active: isDark }"><el-icon :size="15"><Moon /></el-icon></span>
          </button>
        </div>

        <div class="form-container">
          <slot />
        </div>

        <div class="login-copyright">© {{ year }} {{ appName }}</div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { Moon, Sunny } from '@element-plus/icons-vue'
import { updatePreferences, usePreferences } from '@vben/preferences'
import LanguageSwitch from './LanguageSwitch.vue'
import { t } from '../i18n'

const props = withDefaults(defineProps<{
  appName: string
  subtitle?: string
  headline?: string
  description?: string
  points?: string[]
  footer?: string
  logoIcon?: string
}>(), {
  subtitle: '',
  headline: '',
  description: '',
  points: () => [],
  footer: '',
  logoIcon: 'Monitor'
})

const year = computed(() => new Date().getFullYear())
const { isDark } = usePreferences()

function toggleTheme(): void {
  updatePreferences({ theme: { mode: isDark.value ? 'light' : 'dark' } })
}
</script>

<style scoped>
.login-page {
  position: relative;
  width: 100%;
  min-height: 100%;
  overflow-x: hidden;
  overflow-y: auto;
  background: var(--bg-surface);
  color: var(--text-primary);
  -webkit-overflow-scrolling: touch;
}

.mobile-login-header {
  display: none;
}

.login-shell {
  display: flex;
  width: 100%;
  min-height: 100vh;
  min-height: 100dvh;
  background: var(--bg-surface);
}

.brand-panel {
  position: relative;
  display: flex;
  flex: 0 0 54%;
  flex-direction: column;
  width: 54%;
  min-width: 0;
  overflow: hidden;
  padding: 38px clamp(36px, 5vw, 76px) 30px;
  background:
    radial-gradient(circle at 18% 12%, rgba(96, 165, 250, 0.34), transparent 30%),
    linear-gradient(145deg, #1558e8 0%, #2563eb 48%, #1d4ed8 100%);
  color: #fff;
}

.brand-curve {
  position: absolute;
  z-index: 2;
  top: 0;
  right: -1px;
  width: 34%;
  height: 100%;
  pointer-events: none;
}

.brand-grid {
  position: absolute;
  top: 0;
  left: 0;
  width: 45%;
  height: 48%;
  opacity: 0.16;
  background-image: radial-gradient(rgba(255, 255, 255, 0.8) 1px, transparent 1px);
  background-size: 22px 22px;
  mask-image: linear-gradient(135deg, #000, transparent 78%);
  pointer-events: none;
}

.brand-orb {
  position: absolute;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 50%;
  pointer-events: none;
}

.brand-orb-one {
  top: -170px;
  right: 8%;
  width: 380px;
  height: 380px;
  box-shadow: 0 0 0 44px rgba(255, 255, 255, 0.035), 0 0 0 88px rgba(255, 255, 255, 0.025);
}

.brand-orb-two {
  bottom: -190px;
  left: -90px;
  width: 360px;
  height: 360px;
  background: rgba(255, 255, 255, 0.035);
}

.brand-top {
  position: relative;
  z-index: 3;
  display: flex;
  align-items: center;
  gap: 13px;
}

.brand-logo {
  display: flex;
  flex: 0 0 44px;
  align-items: center;
  justify-content: center;
  width: 44px;
  height: 44px;
  border: 1px solid rgba(255, 255, 255, 0.28);
  border-radius: 13px;
  background: rgba(255, 255, 255, 0.16);
  box-shadow: 0 12px 30px rgba(8, 35, 92, 0.22);
  backdrop-filter: blur(8px);
}

.brand-name {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 3px;
}

.brand-name strong {
  overflow: hidden;
  font-size: 19px;
  font-weight: 650;
  letter-spacing: 0.2px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.brand-name span {
  color: rgba(255, 255, 255, 0.58);
  font-size: 9px;
  letter-spacing: 1.8px;
  text-transform: uppercase;
}

.brand-content {
  position: relative;
  z-index: 3;
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  justify-content: center;
  padding: 30px 0 12px;
}

.brand-copy h1 {
  max-width: 520px;
  margin: 0;
  font-size: clamp(28px, 3vw, 44px);
  font-weight: 700;
  line-height: 1.28;
  letter-spacing: 0.5px;
}

.brand-copy p {
  margin: 14px 0 0;
  color: rgba(255, 255, 255, 0.68);
  font-size: 14px;
  line-height: 1.8;
}

.login-illustration {
  display: block;
  width: min(100%, 500px);
  max-height: 34vh;
  margin: 18px auto 4px;
  overflow: visible;
}

.brand-points {
  display: flex;
  flex-wrap: wrap;
  gap: 12px 22px;
  margin: 6px 0 0;
  padding: 0;
  list-style: none;
}

.brand-points li {
  display: flex;
  align-items: center;
  gap: 9px;
  color: rgba(255, 255, 255, 0.78);
  font-size: 12px;
}

.point-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: #93c5fd;
  box-shadow: 0 0 0 4px rgba(147, 197, 253, 0.14);
}

.brand-footer {
  position: relative;
  z-index: 3;
  color: rgba(255, 255, 255, 0.42);
  font-size: 11px;
  letter-spacing: 0.5px;
}

.form-panel {
  position: relative;
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  padding: 28px clamp(28px, 5vw, 76px) 22px;
  background: var(--bg-surface);
}

.login-toolbar {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-height: 36px;
}

.theme-switch {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--border-color);
  border-radius: 999px;
  background: var(--bg-page);
  cursor: pointer;
  transition: 0.18s ease;
}

.theme-option {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 27px;
  height: 27px;
  border-radius: 50%;
  color: var(--text-secondary);
  transition: 0.18s ease;
}

.theme-option.active {
  background: #fff;
  color: #1f2937;
  box-shadow: 0 1px 4px rgba(15, 23, 42, 0.18);
}

.form-container {
  width: 100%;
  max-width: 380px;
  margin: auto;
  padding: 36px 0;
}

.form-container :deep(.el-input__wrapper) {
  min-height: 46px;
  padding: 0 14px;
  border: 1px solid var(--border-color);
  border-radius: 10px;
  background: var(--bg-surface);
  box-shadow: none;
  transition: border-color 0.18s ease, box-shadow 0.18s ease, background 0.18s ease;
}

.form-container :deep(.el-input__wrapper:hover) {
  border-color: var(--brand-500);
}

.form-container :deep(.el-input__wrapper.is-focus) {
  border-color: var(--brand-600);
  background: var(--bg-surface);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--brand-600) 13%, transparent);
}

.form-container :deep(.el-form-item__label) {
  margin-bottom: 5px;
  color: var(--text-regular);
  font-size: 13px;
  font-weight: 500;
}

.form-container :deep(.el-form-item) {
  margin-bottom: 20px;
}

.login-copyright {
  color: var(--text-tertiary);
  font-size: 11px;
  text-align: center;
}

@media (max-width: 1100px) {
  .brand-panel {
    flex-basis: 50%;
    width: 50%;
    padding-right: 42px;
    padding-left: 42px;
  }

  .brand-curve {
    width: 30%;
  }

  .brand-copy h1 {
    font-size: 32px;
  }

  .brand-points {
    flex-direction: column;
    gap: 9px;
  }
}

@media (max-width: 860px) {
  .login-page {
    background: #1e293b !important;
  }

  .login-page.is-light {
    color-scheme: light;
  }

  .login-page.is-dark {
    color-scheme: dark;
  }

  .mobile-login-header {
    position: fixed;
    z-index: 20;
    top: 0;
    right: 0;
    left: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: calc(14px + env(safe-area-inset-top)) 24px 12px;
    color: #fff;
  }

  .mobile-brand {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 10px;
  }

  .mobile-brand-logo {
    display: flex;
    flex: 0 0 32px;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    background: linear-gradient(135deg, #7c3aed, #3b82f6);
    box-shadow: 0 7px 18px rgba(15, 23, 42, 0.22);
  }

  .mobile-brand-name {
    overflow: hidden;
    font-size: 18px;
    font-weight: 650;
    letter-spacing: 0.2px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mobile-actions {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 10px;
  }

  .mobile-actions :deep(.language-button.is-compact) {
    justify-content: center;
    width: 32px;
    padding: 0;
    color: #e2e8f0;
  }

  .mobile-actions :deep(.language-button.is-compact .el-icon) {
    font-size: 18px;
  }

  .mobile-actions .theme-switch {
    border-color: rgba(255, 255, 255, 0.12);
    background: rgba(15, 23, 42, 0.58);
  }

  .mobile-actions .theme-option {
    width: 25px;
    height: 25px;
    color: #94a3b8;
  }

  .mobile-actions .theme-option.active {
    background: #fff;
    color: #1f2937;
  }

  .login-shell {
    display: block;
    min-height: 100vh;
    min-height: 100dvh;
    background: #1e293b !important;
  }

  .brand-panel {
    display: none;
  }

  .form-panel {
    width: 100%;
    min-height: 100vh;
    min-height: 100dvh;
    margin: 0;
    padding: calc(88px + env(safe-area-inset-top)) 24px calc(22px + env(safe-area-inset-bottom));
    background: #1e293b !important;
  }

  .login-toolbar {
    display: none;
  }

  .form-container {
    width: 100%;
    max-width: 400px;
    margin: clamp(40px, 7vh, 64px) auto 0;
    padding: 28px 24px 24px;
    border: 1px solid rgba(148, 163, 184, 0.2);
    border-radius: 8px;
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.18);
  }

  .login-page.is-light .form-container {
    border-color: rgba(255, 255, 255, 0.72);
    background: #fff !important;
    color: #1f2937 !important;
  }

  .login-page.is-dark .form-container {
    background: rgba(30, 41, 59, 0.98) !important;
    color: #f8fafc !important;
  }

  .form-container :deep(.login-form-wrap),
  .form-container :deep(.el-form) {
    background: transparent !important;
  }

  .form-container :deep(.form-head) {
    text-align: center;
  }

  .form-container :deep(.form-head h2),
  .form-container :deep(.login-form-wrap h2) {
    font-size: 24px;
  }

  .login-page.is-light .form-container :deep(.form-head h2),
  .login-page.is-light .form-container :deep(.login-form-wrap h2) {
    color: #111827;
  }

  .login-page.is-dark .form-container :deep(.form-head h2),
  .login-page.is-dark .form-container :deep(.login-form-wrap h2) {
    color: #f8fafc;
  }

  .login-page.is-light .form-container :deep(.hint) {
    color: #6b7280;
  }

  .login-page.is-dark .form-container :deep(.hint) {
    color: #94a3b8;
  }

  .form-container :deep(.form-head p) {
    display: none;
  }

  .form-container :deep(.el-form-item__label) {
    display: none;
  }

  .form-container :deep(.el-form-item) {
    margin-bottom: 20px;
  }

  .form-container :deep(.form-head + .el-form) {
    margin-top: 28px;
  }

  .form-container :deep(.submit) {
    height: 44px;
    border-radius: 6px;
    font-size: 15px;
  }

  .login-page.is-light .form-container :deep(.el-input__wrapper) {
    border-color: #d1d5db !important;
    background: #f3f4f6 !important;
    box-shadow: none !important;
  }

  .login-page.is-light .form-container :deep(.el-input__wrapper:hover) {
    border-color: #9ca3af !important;
  }

  .login-page.is-light .form-container :deep(.el-input__wrapper.is-focus) {
    border-color: #3b82f6 !important;
    background: #fff !important;
    box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.14) !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__wrapper) {
    border-color: #3b475c !important;
    background: #172033 !important;
    box-shadow: none !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__wrapper:hover) {
    border-color: #64748b !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__wrapper.is-focus) {
    border-color: #3b82f6 !important;
    background: #172033 !important;
    box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.16) !important;
  }

  .form-container :deep(.el-input__wrapper) {
    min-height: 44px;
    padding: 0 13px;
    border: 1px solid #3b475c;
    border-radius: 6px;
  }

  .login-page.is-light .form-container :deep(.el-input__inner) {
    color: #111827 !important;
  }

  .login-page.is-light .form-container :deep(.el-input__inner::placeholder) {
    color: #9ca3af !important;
  }

  .login-page.is-light .form-container :deep(.el-input__suffix) {
    color: #6b7280 !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__inner) {
    color: #f8fafc !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__inner::placeholder) {
    color: #94a3b8 !important;
  }

  .login-page.is-dark .form-container :deep(.el-input__suffix) {
    color: #94a3b8 !important;
  }

  .form-container :deep(.el-input__inner) {
    font-size: 16px;
  }

  .login-copyright {
    margin-top: auto;
    padding-top: 24px;
    color: rgba(148, 163, 184, 0.58);
    text-align: center;
  }
}

@media (max-width: 480px) {
  .mobile-login-header {
    padding-right: 24px;
    padding-left: 24px;
  }

  .mobile-brand-name {
    font-size: 18px;
  }

  .form-panel {
    padding-right: 24px;
    padding-left: 24px;
  }

  .form-container {
    padding: 28px 24px 24px;
  }
}

@media (max-height: 700px) and (max-width: 860px) {
  .form-panel {
    padding-top: calc(78px + env(safe-area-inset-top));
  }

  .form-container {
    padding-top: 22px;
    padding-bottom: 22px;
  }
}
</style>
