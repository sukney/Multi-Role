<template>
  <LoginLayout
    :app-name="t('layout.platformConsole')"
    subtitle="Platform Admin Console"
    logo-icon="Monitor"
    :headline="t('auth.loginHeadline')"
    :description="t('auth.loginDescription')"
    :points="[t('auth.platformPoint1'), t('auth.platformPoint2'), t('auth.platformPoint3')]"
    :footer="t('auth.loginFooter')"
  >
    <div class="login-form-wrap">
      <div class="form-head">
        <h2>{{ t('common.signIn') }}</h2>
        <p>{{ t('common.platformLoginHint') }}</p>
      </div>

      <el-form ref="formRef" :model="form" :rules="rules" label-position="top" @submit.prevent="submit">
        <el-form-item prop="account" :label="t('common.username')">
          <el-input
            v-model="form.account"
            name="username"
            :aria-label="t('common.username')"
            autocomplete="username"
            autocapitalize="none"
            :placeholder="t('common.enterUsername')"
          />
        </el-form-item>
        <el-form-item prop="password" :label="t('common.password')">
          <el-input
            v-model="form.password"
            type="password"
            name="password"
            :aria-label="t('common.password')"
            autocomplete="current-password"
            show-password
            :placeholder="t('common.enterPassword')"
            @keyup.enter="submit"
          />
        </el-form-item>
        <el-button type="primary" class="submit" :loading="loading" @click="submit">
          {{ t('common.signIn') }}
        </el-button>
      </el-form>

      <div class="hint">{{ t('common.defaultPlatformAccount') }}</div>
    </div>
  </LoginLayout>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import type { FormInstance, FormRules } from 'element-plus'
import { setOperations } from '@shared/utils/access'
import LoginLayout from '@shared/components/LoginLayout.vue'
import { t } from '@shared/i18n'
import { getMyAccess, login } from '../../api'
import { setMenus, setOperations as persistOperations, setToken, setUser } from '../../store/auth'

const router = useRouter()
const formRef = ref<FormInstance>()
const loading = ref(false)
const form = reactive({ account: 'admin', password: 'admin123' })

const rules: FormRules = {
  account: [{ required: true, message: t('common.enterUsername'), trigger: 'blur' }],
  password: [{ required: true, message: t('common.enterPassword'), trigger: 'blur' }]
}

async function submit() {
  await formRef.value?.validate()
  loading.value = true
  try {
    const res = await login({ account: form.account, password: form.password })
    setToken(res.token)
    const access = await getMyAccess()
    setUser(access.user)
    setMenus(access.menus)
    persistOperations(access.permissions)
    setOperations(access.permissions)
    router.replace('/dashboard')
  } catch {
    // 拦截器已提示
  } finally {
    loading.value = false
  }
}
</script>

<style scoped>
.login-form-wrap {
  width: 100%;
}

.form-head h2 {
  margin: 0;
  color: var(--text-primary);
  font-size: 28px;
  font-weight: 700;
  letter-spacing: 0.3px;
}

.form-head p {
  margin: 10px 0 30px;
  color: var(--text-secondary);
  font-size: 14px;
  line-height: 1.7;
}

.submit {
  width: 100%;
  height: 48px;
  margin-top: 4px;
  border-radius: 10px;
  font-size: 15px;
  font-weight: 600;
  letter-spacing: 1px;
}

.hint {
  margin-top: 22px;
  color: var(--text-secondary);
  font-size: 12px;
  text-align: center;
}
</style>
