import { defineOverridesPreferences } from '@vben/preferences';

/**
 * 应用偏好覆盖项。应用名由平台端传入，
 * 其余覆盖项放在 shared 里统一维护。
 * !!! 更改配置后请清空缓存，否则可能不生效
 */
export function createPreferencesOverrides(name: string) {
  return defineOverridesPreferences({
    app: {
      accessMode: 'backend',
      defaultHomePath: '/dashboard',
      name,
    },
    copyright: {
      companyName: 'Rust Admin',
      date: '2026',
      enable: false,
    },
  });
}
