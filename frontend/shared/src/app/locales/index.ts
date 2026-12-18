import type { Language } from 'element-plus/es/locale';

import type { App } from 'vue';

import type { LocaleSetupOptions } from '@vben/locales';

import {
  $t,
  setupI18n as coreSetup,
  createDayjsLocale,
  createMessageLoader,
  createUiLocale,
  defineLocaleConfig,
} from '@vben/locales';
import { vxeLocaleAdapter, vxeLocales } from '@vben/plugins/vxe-table/locales';
import {
  preferences,
  preferencesManager,
  updatePreferences,
} from '@vben/preferences';

import dayjs from 'dayjs';

import {
  messages as businessMessages,
  setLocale as setBusinessLocale,
} from '../../i18n';

const loadAppMessages = createMessageLoader(
  import.meta.glob('./langs/**/*.json'),
);

const { adapter: ui, locale: elementLocale } = createUiLocale<Language>();

const localeConfig = defineLocaleConfig({
  adapters: {
    dayjs: createDayjsLocale(dayjs.locale),
    ui,
    vxe: vxeLocaleAdapter,
  },
  languages: {
    'zh-CN': {
      label: '简体中文',
      resources: {
        dayjs: () => import('dayjs/locale/zh-cn'),
        ui: () => import('element-plus/es/locale/lang/zh-cn'),
        vxe: vxeLocales['zh-CN'],
      },
    },
    'en-US': {
      label: 'English',
      resources: {
        dayjs: () => import('dayjs/locale/en'),
        ui: () => import('element-plus/es/locale/lang/en'),
        vxe: vxeLocales['en-US'],
      },
    },
  },
  loadMessages: async (lang) => {
    const appMessages = await loadAppMessages(lang);
    const businessLocale = lang === 'en-US' ? 'en' : 'zh-CN';
    return {
      ...appMessages,
      menus: businessMessages[businessLocale].menus,
      profile: businessMessages[businessLocale].profile,
    };
  },
});

export type AppLocale = keyof typeof localeConfig.languages;

async function setupI18n(app: App, options: LocaleSetupOptions = {}) {
  setBusinessLocale(preferences.app.locale === 'en-US' ? 'en' : 'zh-CN');
  await coreSetup(app, {
    ...localeConfig,
    defaultLocale: preferencesManager.getInitialPreferences().app.locale,
    initialLocale: preferences.app.locale,
    missingWarn: !import.meta.env.PROD,
    ...options,
    onLocaleChanged(locale) {
      setBusinessLocale(locale === 'en-US' ? 'en' : 'zh-CN');
      if (preferences.app.locale !== locale) {
        updatePreferences({ app: { locale } });
      }
      return options.onLocaleChanged?.(locale);
    },
  });
}

export { $t, elementLocale, setupI18n };
