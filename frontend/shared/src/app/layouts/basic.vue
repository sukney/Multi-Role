<script lang="ts" setup>
import { computed, watchEffect } from 'vue';

import { useRouter } from 'vue-router';

import { useWatermark } from '@vben/hooks';
import { BasicLayout, LockScreen, UserDropdown } from '@vben/layouts';
import { preferences, usePreferences } from '@vben/preferences';
import { useUserStore } from '@vben/stores';

import { application, useNotificationComponent } from '../context';
import { logout } from '../logout';

const userStore = useUserStore();
const router = useRouter();
const notificationComponent = useNotificationComponent();
const { destroyWatermark, updateWatermark } = useWatermark();
const { isDark } = usePreferences();

const avatar = computed(
  () => userStore.userInfo?.avatar ?? preferences.app.defaultAvatar,
);
const displayName = computed(
  () => userStore.userInfo?.realName || userStore.userInfo?.username || '',
);
const description = computed(() => {
  const currentUser = application.getUser();
  return currentUser?.email || currentUser?.username || userStore.userInfo?.username || '';
});
const userMenus = [
  {
    handler: () => { void router.push('/profile'); },
    icon: 'lucide:user-round',
    text: '个人中心',
  },
];

async function handleLogout() {
  await logout();
}

watchEffect(() => {
  if (!preferences.app.watermark) {
    destroyWatermark();
    return;
  }
  void updateWatermark({
    content: displayName.value,
    advancedStyle: {
      colorStops: [
        {
          color: isDark.value
            ? 'rgba(255, 255, 255, 0.12)'
            : 'rgba(0, 0, 0, 0.12)',
          offset: 0,
        },
        {
          color: isDark.value
            ? 'rgba(255, 255, 255, 0.12)'
            : 'rgba(0, 0, 0, 0.12)',
          offset: 1,
        },
      ],
      type: 'linear',
    },
  });
});
</script>

<template>
  <BasicLayout
    :avatar
    :logo-text="application.name"
    :text="displayName"
    @clear-preferences-and-logout="handleLogout"
    @logout="handleLogout"
  >
    <template #user-dropdown>
      <UserDropdown
        :avatar
        :description
        :menus="userMenus"
        :text="displayName"
        @clear-preferences-and-logout="handleLogout"
        @logout="handleLogout"
      />
    </template>
    <template v-if="notificationComponent" #notification>
      <component :is="notificationComponent" />
    </template>
    <template #lock-screen>
      <LockScreen :avatar @to-login="handleLogout" />
    </template>
  </BasicLayout>
</template>
