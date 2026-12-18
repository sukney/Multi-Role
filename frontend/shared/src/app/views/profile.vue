<script setup lang="ts">
import { computed, onActivated, onMounted, reactive, ref } from 'vue';

import { ElMessage, type FormInstance, type FormRules } from 'element-plus';

import { preferences } from '@vben/preferences';
import { useUserStore } from '@vben/stores';

import { application } from '../context';
import { type ApplicationUser, toBasicUser } from '../application';
import { logout } from '../logout';
import { t } from '../../i18n';

const userStore = useUserStore();
const user = ref<ApplicationUser | null>(application.getUser());
const profileFormRef = ref<FormInstance>();
const avatarInputRef = ref<HTMLInputElement>();
const savingProfile = ref(false);
const uploadingAvatar = ref(false);
const profileForm = reactive({
  name: '',
  email: '',
  phone: '',
  avatar: '',
});
const profileRules = reactive<FormRules>({
  name: [{ max: 21, message: t('profile.nameLength'), trigger: 'blur' }],
  email: [{ type: 'email', message: t('profile.emailInvalid'), trigger: 'blur' }],
  phone: [{ max: 20, message: t('profile.phoneLength'), trigger: 'blur' }],
});

function fillProfileForm(value: ApplicationUser | null) {
  profileForm.name = value?.name || '';
  profileForm.email = value?.email || '';
  profileForm.phone = value?.phone || '';
  profileForm.avatar = value?.avatar || '';
}

fillProfileForm(user.value);

async function loadProfile() {
  try {
    const latest = await application.getOwnProfile();
    user.value = latest;
    fillProfileForm(latest);
    userStore.setUserInfo(toBasicUser(latest));
  } catch {
    // 请求拦截器已提示，保留当前缓存资料。
  }
}

onMounted(loadProfile);

// 标签页会缓存页面：重新激活时回到服务器上的已保存值，
// 避免上次保存失败后残留的输入被当成最新资料再次显示。
onActivated(loadProfile);

async function saveProfile() {
  if (!profileFormRef.value || savingProfile.value) return;
  const valid = await profileFormRef.value.validate().catch(() => false);
  if (!valid) return;
  savingProfile.value = true;
  try {
    const updated = await application.updateOwnProfile({
      name: profileForm.name,
      email: profileForm.email,
      phone: profileForm.phone,
      avatar: profileForm.avatar,
    });
    user.value = updated;
    fillProfileForm(updated);
    userStore.setUserInfo(toBasicUser(updated));
    ElMessage.success(t('profile.profileSaved'));
  } catch {
    // 保存失败回到服务器上的已保存资料，避免失败的头像/字段残留。
    await loadProfile();
  } finally {
    savingProfile.value = false;
  }
}

async function selectAvatar(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file || uploadingAvatar.value) return;
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) {
    ElMessage.error(t('profile.avatarInvalid'));
    return;
  }
  if (file.size > 5 * 1024 * 1024) {
    ElMessage.error(t('profile.avatarTooLarge'));
    return;
  }
  uploadingAvatar.value = true;
  try {
    profileForm.avatar = await resizeAvatar(file);
  } catch {
    ElMessage.error(t('profile.avatarInvalid'));
  } finally {
    uploadingAvatar.value = false;
  }
}

function resizeAvatar(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('read avatar failed'));
    reader.onload = () => {
      const image = new Image();
      image.onerror = () => reject(new Error('decode avatar failed'));
      image.onload = () => {
        const size = 256;
        const canvas = document.createElement('canvas');
        canvas.width = size;
        canvas.height = size;
        const context = canvas.getContext('2d');
        if (!context) {
          reject(new Error('canvas unavailable'));
          return;
        }
        const side = Math.min(image.naturalWidth, image.naturalHeight);
        const sx = (image.naturalWidth - side) / 2;
        const sy = (image.naturalHeight - side) / 2;
        context.drawImage(image, sx, sy, side, side, 0, 0, size, size);
        const webp = canvas.toDataURL('image/webp', 0.85);
        resolve(webp.startsWith('data:image/webp') ? webp : canvas.toDataURL('image/png'));
      };
      image.src = String(reader.result || '');
    };
    reader.readAsDataURL(file);
  });
}

function removeAvatar() {
  profileForm.avatar = '';
}

const passwordFormRef = ref<FormInstance>();
const changingPassword = ref(false);
const passwordForm = reactive({
  old_password: '',
  new_password: '',
  confirm_password: '',
});
const passwordRules = reactive<FormRules>({
  old_password: [{ required: true, message: t('profile.currentPasswordRequired'), trigger: 'blur' }],
  new_password: [
    { required: true, validator: (_rule, value, callback) => {
      if (!value) return callback(new Error(t('profile.newPasswordRequired')));
      if (value.trim().length < 6 || value.length > 255) {
        return callback(new Error(t('profile.passwordLength')));
      }
      if (value === passwordForm.old_password) {
        return callback(new Error(t('profile.samePassword')));
      }
      callback();
    }, trigger: 'blur' },
  ],
  confirm_password: [{ required: true, validator: (_rule, value, callback) => {
    if (!value) return callback(new Error(t('profile.confirmPasswordRequired')));
    if (value !== passwordForm.new_password) return callback(new Error(t('profile.passwordMismatch')));
    callback();
  }, trigger: 'blur' }],
});

function resetPasswordForm() {
  passwordForm.old_password = '';
  passwordForm.new_password = '';
  passwordForm.confirm_password = '';
  passwordFormRef.value?.clearValidate();
}

async function changePassword() {
  if (!passwordFormRef.value || changingPassword.value) return;
  const valid = await passwordFormRef.value.validate().catch(() => false);
  if (!valid) return;
  changingPassword.value = true;
  try {
    await application.changeOwnPassword({
      old_password: passwordForm.old_password,
      new_password: passwordForm.new_password,
    });
    resetPasswordForm();
    ElMessage.success(t('profile.passwordChanged'));
    await logout();
  } catch {
    // 修改失败清空输入，避免把错误的旧密码留在表单里反复重试。
    resetPasswordForm();
  } finally {
    changingPassword.value = false;
  }
}
const activeTab = ref('basic');
const displayName = computed(
  () => profileForm.name.trim() || user.value?.name || userStore.userInfo?.realName || user.value?.username || '',
);
const roles = computed(() => user.value?.roles || user.value?.role_names || []);
const tabs = [
  { value: 'basic', label: t('profile.basic') },
  { value: 'security', label: t('profile.security') },
  { value: 'password', label: t('profile.password') },
  { value: 'notifications', label: t('profile.notifications') },
];
</script>

<template>
  <div class="profile-page">
    <el-card shadow="never" class="page-card profile-card">
      <template #header>
        <div class="profile-heading">{{ t('profile.title') }}</div>
      </template>
      <div class="profile-layout">
        <aside class="profile-sidebar">
          <div class="profile-identity">
            <el-avatar :size="72" :src="profileForm.avatar || user?.avatar || preferences.app.defaultAvatar" />
            <strong>{{ displayName }}</strong>
            <span>{{ user?.username || '-' }}</span>
          </div>
          <el-menu :default-active="activeTab" class="profile-menu" @select="activeTab = $event">
            <el-menu-item v-for="tab in tabs" :key="tab.value" :index="tab.value">
              <span>{{ tab.label }}</span>
            </el-menu-item>
          </el-menu>
        </aside>

        <section class="profile-content">
          <template v-if="activeTab === 'basic'">
            <h2>{{ t('profile.account') }}</h2>
            <p class="profile-hint">{{ t('profile.accountHint') }}</p>
            <div class="avatar-editor">
              <el-avatar :size="88" :src="profileForm.avatar || undefined" />
              <div class="avatar-actions">
                <input
                  ref="avatarInputRef"
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  class="avatar-input"
                  @change="selectAvatar"
                />
                <el-button :loading="uploadingAvatar" @click="avatarInputRef?.click()">
                  {{ t('profile.uploadAvatar') }}
                </el-button>
                <el-button v-if="profileForm.avatar" link type="danger" @click="removeAvatar">
                  {{ t('profile.removeAvatar') }}
                </el-button>
                <span class="profile-hint">{{ t('profile.avatarHint') }}</span>
              </div>
            </div>
            <el-form
              ref="profileFormRef"
              :model="profileForm"
              :rules="profileRules"
              label-position="top"
              class="profile-form"
              @submit.prevent="saveProfile"
            >
              <div class="profile-form-grid">
                <el-form-item :label="t('profile.name')" prop="name">
                  <el-input v-model="profileForm.name" maxlength="21" />
                </el-form-item>
                <el-form-item :label="t('profile.phone')" prop="phone">
                  <el-input v-model="profileForm.phone" maxlength="20" />
                </el-form-item>
                <el-form-item :label="t('profile.email')" prop="email">
                  <el-input v-model="profileForm.email" maxlength="255" type="email" />
                </el-form-item>
                <el-form-item :label="t('profile.username')">
                  <el-input :model-value="user?.username || '-'" disabled />
                </el-form-item>
              </div>
              <el-button type="primary" native-type="submit" :loading="savingProfile">
                {{ t('common.save') }}
              </el-button>
            </el-form>
          </template>

          <template v-else-if="activeTab === 'security'">
            <h2>{{ t('profile.security') }}</h2>
            <p class="profile-hint">{{ t('profile.securityHint') }}</p>
            <el-descriptions :column="1" border>
              <el-descriptions-item :label="t('profile.accountStatus')">
                <el-tag :type="user?.enabled === false ? 'danger' : 'success'">
                  {{ user?.enabled === false ? t('common.disabled') : t('common.enabled') }}
                </el-tag>
              </el-descriptions-item>
              <el-descriptions-item :label="t('profile.roles')">
                <el-tag v-for="role in roles" :key="role" type="info" class="profile-role">{{ role }}</el-tag>
                <span v-if="!roles.length" class="profile-hint">{{ t('profile.noRoles') }}</span>
              </el-descriptions-item>
            </el-descriptions>
          </template>

          <template v-else-if="activeTab === 'password'">
            <h2>{{ t('profile.password') }}</h2>
            <p class="profile-hint">{{ t('profile.passwordHint') }}</p>
            <el-form
              ref="passwordFormRef"
              :model="passwordForm"
              :rules="passwordRules"
              label-position="top"
              class="password-form"
              @submit.prevent="changePassword"
            >
              <el-form-item :label="t('profile.currentPassword')" prop="old_password">
                <el-input v-model="passwordForm.old_password" type="password" show-password autocomplete="current-password" />
              </el-form-item>
              <el-form-item :label="t('profile.newPassword')" prop="new_password">
                <el-input v-model="passwordForm.new_password" type="password" show-password autocomplete="new-password" />
              </el-form-item>
              <el-form-item :label="t('profile.confirmPassword')" prop="confirm_password">
                <el-input v-model="passwordForm.confirm_password" type="password" show-password autocomplete="new-password" />
              </el-form-item>
              <el-button type="primary" native-type="submit" :loading="changingPassword">
                {{ t('profile.changePassword') }}
              </el-button>
            </el-form>
          </template>

          <template v-else>
            <h2>{{ t('profile.notifications') }}</h2>
            <el-alert
              :title="t('profile.platformNotificationHint')"
              type="info"
              :closable="false"
              show-icon
            />
          </template>
        </section>
      </div>
    </el-card>
  </div>
</template>

<style scoped>
.profile-page {
  min-width: 0;
}

.profile-heading {
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.profile-layout {
  display: flex;
  min-height: 480px;
}

.profile-sidebar {
  width: 220px;
  flex-shrink: 0;
  border-right: 1px solid var(--border-color);
  padding-right: 16px;
}

.profile-identity {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 8px 0 24px;
}

.profile-identity strong {
  color: var(--text-primary);
  font-size: 17px;
}

.profile-identity span,
.profile-hint {
  color: var(--text-secondary);
  font-size: 13px;
}

.profile-menu {
  border-right: 0;
  background: transparent;
}

.profile-menu :deep(.el-menu-item) {
  height: 42px;
  margin-bottom: 4px;
  border-radius: 6px;
  color: var(--text-regular);
}

.profile-menu :deep(.el-menu-item.is-active) {
  color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.profile-content {
  flex: 1;
  min-width: 0;
  padding: 4px 0 0 28px;
}

.profile-content h2 {
  margin: 0 0 8px;
  color: var(--text-primary);
  font-size: 16px;
  font-weight: 600;
}

.profile-content .profile-hint {
  margin: 0 0 20px;
}

.profile-role {
  margin: 0 6px 6px 0;
}

.avatar-editor {
  display: flex;
  align-items: center;
  gap: 20px;
  margin-bottom: 24px;
}

.avatar-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}

.avatar-actions .profile-hint {
  flex-basis: 100%;
  margin: 0;
}

.avatar-input {
  display: none;
}

.profile-form {
  max-width: 720px;
}

.profile-form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 20px;
}

.password-form {
  max-width: 440px;
}

@media (max-width: 768px) {
  .profile-layout {
    flex-direction: column;
    min-height: 0;
  }

  .profile-sidebar {
    width: 100%;
    padding: 0 0 12px;
    border-right: 0;
    border-bottom: 1px solid var(--border-color);
  }

  .profile-identity {
    padding-bottom: 12px;
  }

  .profile-content {
    padding: 20px 0 0;
  }

  .profile-content :deep(.el-descriptions__table) {
    table-layout: fixed;
  }

  .avatar-editor {
    align-items: flex-start;
  }

  .profile-form-grid {
    grid-template-columns: 1fr;
  }
}
</style>
