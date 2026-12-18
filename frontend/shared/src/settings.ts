import type { SettingCategoryDefinition } from './types/settings'

/**
 * 系统设置分类目录。
 *
 * 新增设置项时只需在这里声明分类和字段：后端按 `category + JSON config` 存取，
 * 不需要新增 DTO 或 handler。业务模块可在这里追加自己的分类，
 * 或通过 `component: 'xxx'` 挂一个自定义表单组件（如消息推送、对象存储）。
 */
export const settingCategories: SettingCategoryDefinition[] = [
  {
    key: 'payment',
    label: 'settings.payment',
    fields: [
      { key: 'enabled', label: 'settings.paymentEnabled', type: 'switch', default: false },
      {
        key: 'provider',
        label: 'settings.paymentProvider',
        type: 'select',
        default: 'wechat',
        options: [{ label: 'settings.paymentProviderWechat', value: 'wechat' }]
      },
      {
        key: 'app_id',
        label: 'settings.wxAppId',
        type: 'input',
        default: '',
        placeholder: 'settings.wxAppIdPlaceholder'
      },
      {
        key: 'mch_id',
        label: 'settings.wxMchId',
        type: 'input',
        default: '',
        placeholder: 'settings.wxMchIdPlaceholder'
      },
      {
        key: 'api_v3_secret',
        label: 'settings.wxApiV3Secret',
        type: 'password',
        secret: true,
        default: '',
        placeholder: 'settings.wxApiV3SecretPlaceholder'
      },
      {
        key: 'mch_cert_serial',
        label: 'settings.wxMchCertSerial',
        type: 'input',
        default: '',
        placeholder: 'settings.wxMchCertSerialPlaceholder'
      },
      {
        key: 'private_key',
        label: 'settings.wxPrivateKey',
        type: 'textarea',
        secret: true,
        rows: 10,
        default: '',
        placeholder: 'settings.wxPrivateKeyPlaceholder'
      },
      {
        key: 'notify_url',
        label: 'settings.notifyUrl',
        type: 'input',
        default: '',
        placeholder: 'settings.wxNotifyUrlPlaceholder'
      },
      {
        key: 'pay_scene',
        label: 'settings.wxPayScene',
        type: 'select',
        default: 'JSAPI',
        options: [
          { label: 'settings.wxPaySceneJsapi', value: 'JSAPI' },
          { label: 'settings.wxPaySceneNative', value: 'NATIVE' },
          { label: 'settings.wxPaySceneH5', value: 'H5' }
        ]
      },
      {
        key: 'description',
        label: 'settings.wxDescription',
        type: 'input',
        default: '',
        placeholder: 'settings.wxDescriptionPlaceholder'
      }
    ]
  },
  {
    key: 'miniapp',
    label: 'settings.miniapp',
    fields: [
      { key: 'enabled', label: 'settings.miniappEnabled', type: 'switch', default: false },
      { key: 'app_id', label: 'settings.appId', type: 'input', default: '' },
      { key: 'app_secret', label: 'settings.appSecret', type: 'password', secret: true, default: '' }
    ]
  },
  {
    key: 'message-push',
    label: 'settings.message-push',
    component: 'message-push'
  },
  {
    key: 'storage',
    label: 'settings.storage',
    component: 'storage'
  }
]

export function getSettingCategory(key: string) {
  return settingCategories.find((category) => category.key === key)
}

export function createSettingDefaults(category: SettingCategoryDefinition): Record<string, unknown> {
  return Object.fromEntries((category.fields || []).map((field) => [field.key, field.default ?? '']))
}

export function isMaskedSecret(value: unknown): value is { configured?: boolean; masked?: string } {
  return Boolean(value && typeof value === 'object' && !Array.isArray(value) && ('configured' in value || 'masked' in value))
}