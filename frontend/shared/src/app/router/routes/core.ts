import type { RouteRecordRaw } from 'vue-router';

import { LOGIN_PATH } from '@vben/constants';
import { preferences } from '@vben/preferences';

import { application } from '../../context';
import { $t } from '../../locales';

const BasicLayout = () => import('../../layouts/basic.vue');

const fallbackNotFoundRoute: RouteRecordRaw = {
  component: () => import('../../views/_core/fallback/not-found.vue'),
  meta: {
    hideInBreadcrumb: true,
    hideInMenu: true,
    hideInTab: true,
    title: '404',
  },
  name: 'FallbackNotFound',
  path: '/:path(.*)*',
};

const coreRoutes: RouteRecordRaw[] = [
  {
    component: BasicLayout,
    meta: {
      hideInBreadcrumb: true,
      title: 'Root',
    },
    name: 'Root',
    path: '/',
    redirect: preferences.app.defaultHomePath,
    children: [
      {
        component: () => import('../../views/profile.vue'),
        meta: {
          hideInBreadcrumb: true,
          hideInMenu: true,
          ignoreAccess: true,
          title: 'profile.title',
        },
        name: 'Profile',
        path: '/profile',
      },
    ],
  },
  {
    component: application.loginComponent,
    meta: {
      hideInTab: true,
      title: $t('page.auth.login'),
    },
    name: 'Login',
    path: LOGIN_PATH,
  },
  {
    meta: { hideInTab: true, title: $t('page.auth.login') },
    name: 'LoginAlias',
    path: '/login',
    redirect: LOGIN_PATH,
  },
];

export { coreRoutes, fallbackNotFoundRoute };
