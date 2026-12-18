import { computed, ref } from 'vue'
import { createI18n } from 'vue-i18n'
import zhCn from 'element-plus/es/locale/lang/zh-cn'
import en from 'element-plus/es/locale/lang/en'

export type AppLocale = 'zh-CN' | 'en'

export const messages = {
  'zh-CN': {
    common: {
      language: '语言',
      search: '搜索',
      save: '保存',
      saving: '保存中',
      cancel: '取消',
      confirm: '确认',
      edit: '编辑',
      delete: '删除',
      create: '新增',
      enabled: '启用',
      disabled: '停用',
      actions: '操作',
      noData: '暂无数据',
      loading: '加载中',
      logout: '退出登录',
      platformAdmin: '平台管理员',
      notLoggedIn: '未登录',
      noMatchingMenus: '没有匹配的菜单',
      noAssignedMenus: '当前角色未分配菜单',
      searchMenus: '搜索菜单',
      reset: '重置', query: '查询', username: '用户名', password: '密码', signIn: '登录',
      enterPassword: '请输入密码', enterUsername: '请输入用户名',
      defaultPlatformAccount: '默认账号：admin / admin123',
      platformLoginHint: '使用平台管理员账号进入控制台',
      executionLogs: '执行日志',
      close: '关闭', saveSuccess: '保存成功', deleteSuccess: '删除成功'
    },
    actions: {
      createUser: '新建用户', resetPassword: '重置密码', unlock: '解锁',
      createOrg: '新建部门', createChildOrg: '新增子部门', createRole: '新建角色', assignMenus: '分配菜单',
      createMenu: '新建菜单',
      editCron: '编辑 Cron', viewLogs: '查看日志',
      previous: '上一条', next: '下一条', close: '关闭'
    },
    status: {
      success: '成功', failed: '失败', locked: '已锁定', normal: '正常', unassigned: '未分配',
      noOrgs: '未选择部门', notExecuted: '未执行', present: '已存在', missing: '缺失',
      noStrategy: '未绑定策略',
      menu: '菜单', directory: '目录', button: '按钮',
      scopeAll: '全部可见', scopeOrg: '所在部门可见', scopeOrgAndChildren: '所在部门及子级可见',
      scopeCustom: '选择的部门可见', scopeSelf: '仅本人可见'
    },
    layout: {
      platformConsole: '平台管理后台', serviceHealthy: '服务运行正常',
      expandSidebar: '展开侧边栏', collapseSidebar: '收起侧边栏', openSidebar: '打开导航菜单', toggleSidebar: '切换侧边栏',
      switchToLight: '切换到浅色模式', switchToDark: '切换到深色模式'
    },
    preferences: {
      title: '偏好设置', appearance: '外观', layout: '布局', general: '通用', theme: '主题',
      light: '浅色', dark: '深色', followSystem: '跟随系统', builtinTheme: '内置主题', radius: '圆角',
      fontSize: '字体大小', fontSizeHint: '调整全局字体大小，实时预览效果', sidebar: '侧边栏',
      layoutMode: '布局模式', contentFullscreen: '内容全屏', exitFullscreen: '退出内容全屏',
      showSidebar: '显示侧边栏', collapseSidebar: '收起侧边栏', sidebarDraggable: '侧边栏菜单拖拽',
      sidebarExpandOnHover: '鼠标悬停展开', sidebarCollapsedShowTitle: '折叠显示菜单名', sidebarAutoActivateChild: '自动激活子菜单',
      sidebarButton: '显示按钮', collapseButton: '折叠按钮', fixedButton: '固定按钮',
      accordionMenu: '手风琴菜单', sidebarWidth: '侧边栏宽度',
      header: '顶栏', showHeader: '显示顶栏', fixedHeader: '固定顶栏', content: '内容', wide: '流式', boxed: '定宽',
      enableTabs: '启用标签栏', showFooter: '显示页脚', language: '语言', languageHint: '选择界面显示语言',
      dynamicTitle: '动态标题', storageHint: '偏好设置保存在当前浏览器中，仅影响当前管理端。',
      copy: '复制偏好设置', reset: '重置偏好设置', copySuccess: '偏好设置已复制', copyFailed: '复制失败，请检查浏览器权限',
      resetSuccess: '已恢复默认偏好设置',
      darkMode: '深色模式', navLayoutMode: '导航栏模式', menuTheme: '菜单主题', interfaceFeatures: '界面功能',
      splitMenu: '分割菜单', fixedExpandMenu: '固定展开菜单', closeMenuOnRouteChange: '切换页面关闭菜单',
      menuSearch: '菜单搜索', fixedSidebar: '固定 Sidebar', autoCloseTabsOnFold: '折叠菜单时自动收起标签页',
      layoutOptions: '布局选项', mixedTrigger: '混合菜单触发方式', click: '点击', hover: '悬停',
      headerMenuAlign: '顶部菜单位置', center: '居中', right: '右对齐', sidebarButtonPosition: '菜单折叠按钮位置',
      top: '顶部', bottom: '底部', contentWidth: '内容区域宽度', autoLock: '自动锁屏', noAutoLock: '不自动锁屏',
      minutes: '分钟', interfaceDisplay: '界面显示', breadcrumb: '面包屑', breadcrumbIcon: '面包屑图标',
      locked: '屏幕已锁定', lockedHint: '长时间无操作，点击按钮继续使用。', unlock: '解锁',
      layoutModes: {
        vertical: '垂直', doubleColumn: '双列菜单', horizontal: '水平',
        sidebarNav: '侧边导航', mixedVertical: '混合垂直', mixedDoubleColumn: '混合双列'
      },
      colors: { default: '默认', violet: '紫罗兰', pink: '樱花粉', amber: '柠檬黄', cyan: '天蓝色', green: '浅绿色', slate: '石板灰', orange: '橙黄色', red: '玫瑰红' }
    },
    tabs: {
      refresh: '刷新', closeCurrent: '关闭当前', closeOthers: '关闭其他', closeLeft: '关闭左侧', closeRight: '关闭右侧',
      maximize: '标签栏操作', fullscreen: '全屏显示', exitFullscreen: '退出全屏'
    },
    table: {
      keyword: '关键字查询', filter: '过滤器', relation: '条件关系', and: '并且 (And)', or: '或者 (Or)',
      combineHint: '条件之间按所选关系组合', addFilter: '增加过滤条件', noFilters: '暂未添加更多过滤条件',
      clear: '清空条件', apply: '应用', import: '导入', export: '导出', columnSettings: '列设置',
      show: '显示', name: '名称', width: '宽度', sort: '排序', fixed: '固定'
    },
    selectTable: {
      placeholder: '请选择', searchPlaceholder: '输入关键字查询', noData: '暂无可选数据',
      clearSelected: '清空已选', selectPage: '选择当前页', selectedCount: '已选 {count} 项', loadFailed: '加载失败，请重试'
    },
    filter: {
      field: '字段', Equal: '等于', NotEqual: '不等于', Contains: '包含', NotContains: '不包含',
      StartsWith: '开头是', EndsWith: '结尾是', GreaterThan: '大于', GreaterThanOrEqual: '大于等于',
      LessThan: '小于', LessThanOrEqual: '小于等于', Range: '数值范围', DateRange: '日期范围',
      Any: '属于（IN）', NotAny: '不属于（NOT IN）', to: '至', startDate: '开始日期', endDate: '结束日期',
      min: '下限', max: '上限', multiSelect: '可多选', commaSeparated: '逗号分隔，如 1,2,3',
      select: '请选择', selectDate: '选择日期', number: '数值', value: '过滤值', yes: '是', no: '否',
      deleteGroup: '删除分组', addCondition: '增加条件', addGroup: '增加分组',
      today: '今天', last7Days: '近 7 天', last30Days: '近 30 天'
    },
    scheduledTask: {
      task: '任务', commonPresets: '常用', cronUpdated: 'Cron 已更新，调度已重排', cronRequired: '请输入 Cron 表达式',
      cronPlaceholder: '例如：0 */5 * * * *', cronHint: '6 字段：秒 分 时 日 月 周。示例：',
      everyMinute: '每分钟', every5Minutes: '每 5 分钟', everyHour: '每小时', dailyAtThree: '每天 03:00（UTC）',
      pageTip: '任务动作由后端内置，这里只能修改 Cron 表达式（6 字段：秒 分 时 日 月 周）与查看执行历史。调度按 UTC 时区解释表达式，页面时间按浏览器本地时区展示。'
    },
    logDetail: {
      title: '操作日志详情', logId: '日志 ID', account: '操作账号', requestMethod: '请求方法',
      responseStatus: '响应状态', requestPath: '请求路径', duration: '耗时', clientIp: '客户端 IP', operationTime: '操作时间',
      query: '查询参数（Query）', requestBody: '请求入参（Request Body）', responseBody: '返回内容（Response Body）',
      platform: '平台', doubleClickHint: '双击日志行查看完整详情', recordNotFound: '未找到对应的日志记录', switchFailed: '日志切换失败，请重试'
    },
    errorDetail: {
      title: '系统错误详情', logId: '日志 ID', level: '级别', method: '请求方法', status: '响应状态',
      path: '请求路径', ip: '客户端 IP', time: '发生时间', summary: '错误摘要', detail: '程序异常与堆栈',
      view: '查看详情', doubleClickHint: '双击错误行查看完整异常与堆栈', copy: '复制详情',
      copied: '错误详情已复制', copyFailed: '复制失败，请手动选择文本复制'
    },
    tableSettings: {
      title: '表格设置', size: '尺寸', style: '样式', large: '大', medium: '中', small: '小',
      border: '边框', striped: '斑马纹', refresh: '刷新', importData: '导入数据',
      importHint: '请先下载模板，按表头填写后保存为 CSV，再上传导入。', downloadTemplate: '下载导入模板',
      chooseFile: '选择文件', noFile: '未选择文件', parsedRows: '已解析 {count} 行数据', startImport: '开始导入',
      exportSuccess: '已导出 {count} 条数据', noImportData: '文件中没有可导入的数据', parseFailed: '文件解析失败',
      importResult: '导入完成，成功 {success} 条，失败 {failed} 条', imported: '已导入 {count} 条数据', parsedSuccess: '已解析 {count} 条数据',
      resetColumnSuccess: '已恢复默认列设置'
    },
    auth: {
      sessionExpired: '登录已过期',
      permissionDenied: '权限不足',
      expiredDescription: '登录已过期，是否重新登录？',
      deniedDescription: '当前账号权限不足，是否重新登录？',
      relogin: '重新登录',
      stay: '留在当前页',
      wrongCredentials: '账号或密码错误',
      noPermission: '无权访问该资源',
      requestFailed: '请求失败',
      loginHeadline: '开箱即用的中后台管理系统', loginDescription: '输入您的个人详细信息开始使用！', loginFooter: '安全 · 稳定 · 高效',
      platformPoint1: '平台统一控制台，集中管理用户与权限', platformPoint2: '用户、角色、权限精细授权', platformPoint3: '平台菜单与导航集中配置'
    },
    menus: {
      platform_dashboard: '仪表盘', platform_users: '用户管理',
      platform_roles: '角色管理', platform_orgs: '部门管理', platform_menus: '菜单管理',
      platform_scheduled_tasks: '定时任务', platform_login_logs: '登录日志',
      platform_operation_logs: '操作日志', platform_error_logs: '系统错误日志',
      platform_settings: '系统设置', platform_files: '文件管理', platform_cache_test: '缓存测试', platform_dictionaries: '数据字典', platform_translations: '翻译管理',
      platform_access_group: '用户与权限',
      platform_system_group: '系统配置', platform_audit_group: '日志审计',
      platform_message_group: '消息管理', platform_message_center: '消息中心',
      platform_message_announcements: '发送消息', platform_message_templates: '消息模板',
      platform_message_deliveries: '发送记录',
    },
    message: {
      title: '标题', content: '正文', level: '级别', channels: '推送渠道',
      channelInapp: '站内信', channelMiniapp: '小程序订阅消息', recipient: '接收人', recipientType: '接收人类型',
      recipientAll: '全体用户', recipientRole: '按角色', recipientOrg: '按部门', recipientUsers: '指定人员',
      selectRecipient: '选择接收对象', includeChildren: '包含下级部门',
      recipientHelp: '全体用户面向所有启用账号；按角色/部门/指定人员时请在下方选择具体对象。部门可勾选“包含下级部门”。',
      recipientGroupPlatform: '平台后台用户',
      openidBound: '已绑定小程序',
      openidUnbound: '未绑定 openid',
      miniappChannelHint: '小程序订阅消息按用户 openid 定向发送，仅对已绑定 openid 的用户投递；未绑定的收件人会在发送记录中标记失败。',
      miniappTemplate: '小程序订阅模板',
      miniappTemplatePlaceholder: '选择本次发送使用的微信订阅模板（留空用通道默认）',
      expiresAt: '过期时间', expiresAtPlaceholder: '留空表示长期有效',
      publishAnnouncement: '发送消息', publishResultTitle: '发送结果',
      resultMessageId: '消息 ID', resultRecipientCount: '收件人数', resultDeliveryCount: '投递任务数', resultCreatedAt: '发送时间',
      revoke: '撤回消息', revokeSuccess: '消息已撤回',
      announcementSuccessWithDelivery: '发送成功：{count} 名收件人，生成 {deliveries} 个投递任务',
      inAppOnly: '发送成功：{count} 名收件人（仅站内信，无外部投递任务）',
      titleRequired: '请输入消息标题', contentRequired: '请输入消息正文',
      channelsRequired: '请至少选择一个推送渠道', recipientRequired: '请选择接收对象',
      template: '消息模板', templatePlaceholder: '请选择（可不选，直接手填标题和正文）',
      templateApplied: '已套用模板“{name}”，占位符按模板变量渲染',
      variables: '模板变量 (JSON)', variablesPlaceholder: "{'{'}\"name\":\"张三\",\"orderNo\":\"A1001\"{'}'}",
      variablesInvalid: '模板变量必须是合法的 JSON 对象',
      jumpUrl: '跳转地址', jumpUrlPlaceholder: '如 /message-center 或 https://…，点击消息后跳转',
      sendMessage: '发送消息',
      markAllRead: '全部已读', markRead: '标记已读', markReadSuccess: '已标记为已读', markAllReadSuccess: '已全部标记为已读',
      readStatus: '已读状态', all: '全部', unread: '未读', read: '已读',
      category: '分类', category_system: '系统通知', category_announcement: '公告', category_todo: '待办',
      level_info: '普通', level_warning: '提醒', level_critical: '紧急',
      view: '查看', hide: '隐藏', hideConfirm: '确定隐藏这条消息吗？隐藏后仅对当前账号不可见。',
      detail: '消息详情', sender: '发送方', time: '时间', bizType: '业务类型', openRelated: '打开关联页面',
      recentMonth: '近 30 天',
      createTemplate: '新建模板', editTemplate: '编辑模板',
      templateName: '模板名称', templateCode: '模板编码', titleTemplate: '标题模板', contentTemplate: '正文模板',
      defaultChannels: '默认渠道', enabled: '启用', updatedAt: '更新时间',
      templateHint: '占位符使用单花括号，例如 {example}；未提供的变量会原样保留。',
      templateCodeRequired: '请输入模板编码', templateNameRequired: '请输入模板名称',
      titleTemplateRequired: '请输入标题模板', contentTemplateRequired: '请输入正文模板',
      deleteTemplateConfirm: '确定删除模板“{name}”吗？此操作不可恢复。',
      deliveryStatus: '投递状态', channel: '通道', attempts: '尝试次数', lastError: '最近错误',
      delivery_pending: '待发送', delivery_sending: '发送中', delivery_retry: '待重试',
      delivery_success: '成功', delivery_failed: '失败', delivery_skipped: '已跳过',
      viewLogs: '尝试日志', retry: '重试', retryConfirm: '确定重试失败任务“{title}”吗？', retrySuccess: '已提交重试，当前状态：{status}',
      deliveryLogs: '投递尝试日志', attemptNo: '第几次尝试', httpStatus: 'HTTP 状态', durationMs: '耗时(ms)',
      errorCode: '错误码', errorMessage: '错误信息', requestPreview: '请求预览', responsePreview: '响应预览',
      bellTitle: '消息通知', bellUnread: '{count} 条未读', bellViewAll: '查看全部消息', bellEmpty: '暂无未读消息',
      bellNewMessage: '新消息', bellConnectionLost: '实时连接已断开，正在重连…'
    },
    dashboard: {
      greeting: '你好，{name}', admin: '管理员', platformWelcome: '欢迎回到平台控制台。在这里统一管理平台用户、角色权限与菜单配置。',
      currentRole: '当前角色', userCount: '用户数量', roleCount: '角色数量', platformUsers: '平台用户',
      shortcuts: '快捷入口', shortcutsHint: '常用功能一键直达', overview: '系统概览',
      loginAccount: '登录账号', loginAccounts: '可登录账号', permissionGroups: '权限分组',
      usersDesc: '维护平台账号与角色',
      rolesDesc: '分配菜单与按钮权限', menusDesc: '配置平台导航结构', noRoles: '未分配角色',
      platformTip: '平台后台负责平台用户、角色权限与全局菜单的统一维护。'
    },
    profile: {
      title: '个人中心', basic: '基本设置', security: '安全设置', password: '修改密码', notifications: '新消息提醒',
      currentPassword: '当前密码', newPassword: '新密码', confirmPassword: '确认新密码', changePassword: '确认修改密码',
      currentPasswordRequired: '请输入当前密码', newPasswordRequired: '请输入新密码', confirmPasswordRequired: '请再次输入新密码',
      passwordLength: '新密码长度必须为 6–255 个字符', samePassword: '新密码不能与当前密码相同',
      passwordMismatch: '两次输入的新密码不一致', passwordChanged: '密码修改成功，请使用新密码重新登录',
      account: '账户信息', accountHint: '修改当前登录账户的基本资料', username: '用户名', name: '姓名', email: '邮箱', phone: '手机号',
      avatar: '头像', uploadAvatar: '上传头像', removeAvatar: '移除头像', avatarHint: '支持 PNG、JPG、WebP，自动裁剪压缩为 256×256。',
      nameLength: '姓名不能超过 21 个字符', emailInvalid: '请输入正确的邮箱地址', phoneLength: '手机号不能超过 20 个字符',
      avatarInvalid: '请选择有效的 PNG、JPG 或 WebP 图片', avatarTooLarge: '图片不能超过 5MB', profileSaved: '个人资料已保存',
      userId: '用户 ID', roles: '角色', accountStatus: '账户状态', noRoles: '未分配角色',
      securityHint: '账户状态与已分配角色', passwordHint: '设置当前账户的新密码，修改成功后需要使用新密码重新登录。',
      platformNotificationHint: '平台公告与系统消息会在顶部通知入口展示。'
    },
    settings: {
      title: '系统设置', description: '每个页签对应一组独立设置，保存后立即生效。',
      effective: '当前生效配置', payment: '支付设置', miniapp: '小程序设置',
      paymentEnabled: '启用支付', provider: '支付提供商', notifyUrl: '支付回调地址',
      paymentProvider: '支付提供商', paymentProviderWechat: '微信支付（WeChat Pay V3）',
      paymentHint: '微信支付 V3 下单参数中，AppID（appid）、商户号（mchid）、商品描述（description）与回调地址（notify_url）在本页配置；商户订单号 out_trade_no、订单金额 amount.total（单位：分）、支付者 openid（payer）由系统下单时自动生成，无需填写。回调地址必须是外网可访问的 HTTPS URL；APIv3 密钥与商户私钥仅加密保存在服务端，输入框留空表示沿用已保存的值。',
      wxAppId: '公众号/小程序 AppID', wxAppIdPlaceholder: '微信开放平台或公众平台申请的应用唯一标识，需与商户号绑定',
      wxMchId: '微信商户号', wxMchIdPlaceholder: '微信支付系统分配给商户的唯一标识，例如 1600000000',
      wxApiV3Secret: 'APIv3 密钥', wxApiV3SecretPlaceholder: '在微信商户平台设置的 32 位 APIv3 密钥',
      wxMchCertSerial: '商户证书序列号', wxMchCertSerialPlaceholder: '商户 API 证书序列号（apiclient_cert.pem 对应的序列号）',
      wxPrivateKey: '商户 API 私钥', wxPrivateKeyPlaceholder: '粘贴 apiclient_key.pem 的完整 PEM 内容，包含 -----BEGIN PRIVATE KEY----- 与 -----END PRIVATE KEY----- 行',
      wxNotifyUrlPlaceholder: 'https://your-domain.com/platform/public/pay/notify',
      wxPayScene: '支付场景', wxPaySceneJsapi: 'JSAPI（公众号/小程序内支付）', wxPaySceneNative: 'NATIVE（扫码支付）', wxPaySceneH5: 'H5（手机浏览器支付）',
      wxDescription: '默认商品描述', wxDescriptionPlaceholder: '展示在微信支付凭证中，需真实反映商品信息，不超过 127 个字符',
      miniappEnabled: '启用小程序', appId: '小程序 AppID', appSecret: '小程序 AppSecret',
      jsonConfig: '高级配置（JSON）', saved: '设置已保存', invalidJson: '扩展配置必须是有效的 JSON 对象',
      'message-push': '消息推送', wecom: '企业微信', dingtalk: '钉钉', sms: '短信',
      messageSecretHint: '密钥和 WebHook 仅显示脱敏状态；输入框留空表示沿用现有凭据。保存仅提交实际修改的覆盖项。',
      secretConfigured: '已配置，留空则沿用现有值', formNotReady: '设置表单尚未加载，请稍后重试',
      enabled: '启用通道', webhook: '机器人 WebHook', signSecret: '钉钉签名密钥', secretPlaceholder: '留空则沿用现有密钥',
      signName: '短信签名', templateCode: '短信模板编码', testSuccess: '通道测试成功',
      testChannel: '测试通道', testFailed: '通道测试失败', testChannelHint: '测试使用已保存的通道配置，不会保存当前未提交的修改。',
      aliyun: '阿里云', tencent: '腾讯云',
      miniappSubscribe: '小程序订阅消息',
      miniappAppId: '小程序 AppID', miniappAppSecret: '小程序 AppSecret',
      miniappTemplateId: '订阅消息模板 ID', miniappTemplateIdPlaceholder: '微信公众平台「订阅消息」模板 ID，如 xxxxxxxxx',
      miniappPage: '点击跳转页面', miniappPagePlaceholder: '可选，如 pages/message/detail?id=消息ID；留空跳转小程序首页',
      miniappState: '小程序版本', miniappStateFormal: '正式版 formal', miniappStateTrial: '体验版 trial', miniappStateDeveloper: '开发版 developer',
      miniappFieldMap: '字段映射 JSON', miniappFieldMapPlaceholder: '可选，业务变量 → 模板字段 key，如 title→thing1、content→thing2；留空使用默认映射',
      miniappFieldMapInvalid: '模板字段映射必须是合法 JSON 对象',
      miniappTemplates: '订阅消息模板列表',
      miniappTemplateIndex: '模板 {n}',
      miniappTemplateEnabled: '启用',
      miniappTemplateDefault: '默认',
      miniappTemplateDelete: '删除',
      miniappTemplateName: '模板名称',
      miniappTemplateNamePlaceholder: '如：订单完成通知',
      miniappTemplateCode: '模板编码',
      miniappTemplateCodePlaceholder: '英文标识，如 order_done，发布时按此选择',
      miniappTemplateStateInherit: '留空使用通道默认版本',
      miniappTemplateAdd: '添加模板',
      miniappTemplateEmpty: '尚未配置模板，点击「添加模板」；旧版单模板配置会在首次打开时自动迁移为默认模板。',
      miniappTemplateCodeRequired: '模板编码和微信模板 ID 必填',
      miniappTemplateCodeDuplicate: '模板编码重复：{code}',
      miniappHint: '订阅消息按用户 openid 定向发送：需先在「平台用户」中维护该用户的小程序 openid，且用户已在小程序端授权订阅。测试按钮仅校验配置完整性，不实际发送。',
      storage: '对象存储', storageEnabled: '启用文件上传', storageProvider: '存储类型',
      storageHint: '永久密钥仅加密保存在服务端。文件由浏览器使用临时签名直传私有桶，不经过应用服务器。',
      maxFileSize: '单文件大小上限', multipartThreshold: '分片上传阈值', partSize: '分片大小',
      pathStyle: 'Path-style 地址', endpoint: 'Endpoint', bucket: '存储桶',
      testStorage: '测试存储连接', storageTestHint: '测试使用已保存的配置，在私有桶中上传、校验并删除一个极小临时对象。',
      storageThresholdInvalid: '分片阈值不能超过单文件大小上限', storageProviderRequired: '请完整填写当前存储类型的地址、存储桶、区域和凭据',
    },
    file: {
      title: '文件管理', description: '上传、预览、下载并管理当前权限范围内的私有文件。',
      refresh: '刷新', selectFiles: '选择文件', uploadHint: '支持批量上传；大文件自动分片，失败后保留会话以便续传。',
      statusWaiting: '等待上传', statusHashing: '正在计算校验值', statusUploading: '上传中',
      statusCompleted: '已完成', statusFailed: '失败', statusCancelled: '已取消',
      invalidFile: '{name} 为空文件或类型不受支持', uploadFailed: '上传失败，请重试', retry: '重试', cancel: '取消', remove: '移除',
      allProviders: '全部存储类型', allMimes: '全部文件类型', allStatuses: '全部状态',
      mimeImage: '图片', mimeText: '文本', mimeAudio: '音频', mimeVideo: '视频', mimeOffice: '办公文档', mimeOther: '文件',
      name: '文件名', size: '大小', mime: 'MIME 类型',
      provider: '存储类型', status: '状态', createdAt: '上传时间', actions: '操作',
      empty: '暂无文件', searchPlaceholder: '搜索文件名', preview: '预览', previewUnavailable: '该文件暂不支持在线预览', previewFailed: '预览失败，请稍后重试',
      download: '下载', downloadFailed: '下载失败，请稍后重试', copyLink: '复制临时链接', linkCopied: '临时访问链接已复制', copyFailed: '复制失败，请检查浏览器权限',
      rename: '重命名', renameHint: '请输入新的文件名', nameRequired: '文件名不能为空', renameSuccess: '重命名成功',
      delete: '删除文件', deleteConfirm: '确定删除“{name}”吗？此操作不可恢复。', deleteSuccess: '删除成功', actionFailed: '操作失败，请稍后重试',
      cancelConfirm: '确定取消这个上传吗？云端分片或临时对象将被清理。', cancelSuccess: '上传已取消',
      resumeTitle: '续传文件', resume: '续传', resumeHint: '请选择与上次上传完全相同的文件。系统会核对大小和 SHA-256，并只上传缺失分片。',
      chooseSameFile: '选择原文件', resumeSuccess: '文件上传完成'
    },
    image: {
      empty: '暂无图片', select: '选择图片', change: '更换图片', remove: '移除',
      hint: '支持 JPG、PNG、WebP、BMP，单张不超过 {size} MiB；上传前可裁剪。',
      invalidImage: '仅支持 JPG、PNG、WebP、BMP 格式的图片', tooLarge: '图片不能超过 {size}',
      cropTitle: '裁剪图片', cropHint: '拖拽裁剪框选择保留区域，确认后自动上传。', ratioFree: '自由',
      confirmCrop: '应用并上传', cancelCrop: '取消', cropFailed: '裁剪失败，请重新选择图片',
      uploading: '图片上传中 {progress}%', uploadFailed: '图片上传失败', retry: '重试',
      existing: '已上传，点击「更换图片」可重新裁剪', previewFailed: '图片回显失败，请刷新后重试'
    },
    dictionary: {
      title: '全局数据字典', description: '平台统一维护的全局数据字典。',
      types: '字典类型', items: '字典项', typeCode: '类型编码', typeName: '类型名称', typeDescription: '说明',
      itemCount: '字典项数', value: '字典值', label: '字典标签', tagType: '标签样式', extra: '扩展信息（JSON）',
      sort: '排序', createType: '新增类型', editType: '编辑类型', createItem: '新增字典项', editItem: '编辑字典项',
      selectType: '选择字典类型', keyword: '搜索编码或名称', readOnly: '全局字典由平台统一维护。',
      required: '请填写所有必填项', deleteTypeConfirm: '确定删除字典类型“{code}”及其全部字典项吗？',
      deleteItemConfirm: '确定删除字典项“{value}”吗？'
    },
    translation: {
      title: '翻译管理', description: '响应消息保存在数据表中，运行时优先读取缓存；缺失项会自动入库，并按配置调用 AI 翻译。',
      total: '翻译项', enabled: '已启用', cached: '缓存条目', pending: '待翻译', translated: '已翻译', failed: '翻译失败',
      serviceStatus: 'AI 翻译服务', autoTranslate: '自动翻译', providerReady: '接口已配置', providerMissing: '接口未配置',
      baseUrl: '接口地址', model: '模型', timeout: '超时', create: '新增翻译', edit: '编辑翻译',
      sourceText: '中文原文', sourcePlaceholder: "例如：账号已锁定，请 {'{'}{'}'} 分钟后重试", translatedText: '英文译文',
      translatedPlaceholder: '可先留空，保存后由 AI 或人工补充', targetLanguage: '目标语言', status: '状态',
      provider: '来源', lastError: '最近错误', createdAt: '创建时间', updatedAt: '更新时间', actions: '操作',
      aiTranslate: 'AI 翻译', batchTranslate: '批量翻译待处理项', refreshCache: '刷新缓存',
      cacheRefreshed: '缓存已刷新', translationComplete: '翻译完成', batchResult: '批量翻译完成：成功 {translated} 条，失败 {failed} 条',
      deleteConfirm: '确定删除翻译项“{source}”吗？删除后若再次遇到该消息会重新入库。', requiredSource: '请输入中文原文',
      templateHint: "动态消息请使用 {'{'}{'}'} 占位符，例如：账号已锁定，请 {'{'}{'}'} 分钟后重试。", manualHint: '留空保存后状态为待翻译；人工填写后立即生效。',
      autoHint: '自动翻译需要同时开启 I18N_AUTO_TRANSLATE 并配置密钥、接口地址和模型。', disabledHint: '停用后该消息不再使用数据库译文，也不会触发自动翻译。',
      allStatuses: '全部状态', allEnabled: '全部启用状态', enabledOnly: '仅启用', disabledOnly: '仅停用',
      searchSource: '搜索原文或译文', filterStatus: '翻译状态', filterEnabled: '启用状态',
      pendingStatus: '待翻译', translatedStatus: '已翻译', failedStatus: '失败',
      providerManual: '人工', providerAi: 'AI', providerNone: '未翻译', noError: '无', seconds: '秒'
    }
  },
  en: {
    common: {
      language: 'Language', search: 'Search', save: 'Save', saving: 'Saving', cancel: 'Cancel',
      confirm: 'Confirm', edit: 'Edit', delete: 'Delete', create: 'Create', enabled: 'Enabled',
      disabled: 'Disabled', actions: 'Actions', noData: 'No data', loading: 'Loading', logout: 'Sign out',
      platformAdmin: 'Platform administrator', notLoggedIn: 'Not signed in', noMatchingMenus: 'No matching menus',
      noAssignedMenus: 'No menus assigned to this role', searchMenus: 'Search menus',
      reset: 'Reset', query: 'Search', username: 'Username', password: 'Password', signIn: 'Sign in',
      enterPassword: 'Enter your password', enterUsername: 'Enter your username',
      defaultPlatformAccount: 'Default account: admin / admin123',
      platformLoginHint: 'Sign in with a platform administrator account',
      executionLogs: 'Execution logs',
      close: 'Close', saveSuccess: 'Saved successfully', deleteSuccess: 'Deleted successfully'
    },
    actions: {
      createUser: 'Create user', resetPassword: 'Reset password', unlock: 'Unlock',
      createOrg: 'Create department', createChildOrg: 'Create child department', createRole: 'Create role', assignMenus: 'Assign menus',
      createMenu: 'Create menu',
      editCron: 'Edit Cron', viewLogs: 'View logs',
      previous: 'Previous', next: 'Next', close: 'Close'
    },
    status: {
      success: 'Success', failed: 'Failed', locked: 'Locked', normal: 'Normal', unassigned: 'Unassigned',
      noOrgs: 'No departments selected', notExecuted: 'Not run', present: 'Present', missing: 'Missing',
      noStrategy: 'No strategy',
      menu: 'Menu', directory: 'Directory', button: 'Button',
      scopeAll: 'All departments', scopeOrg: 'Own department', scopeOrgAndChildren: 'Own department and descendants',
      scopeCustom: 'Selected departments', scopeSelf: 'Own records only'
    },
    layout: {
      platformConsole: 'Platform Admin Console', serviceHealthy: 'Service healthy',
      expandSidebar: 'Expand sidebar', collapseSidebar: 'Collapse sidebar', openSidebar: 'Open navigation', toggleSidebar: 'Toggle sidebar',
      switchToLight: 'Switch to light mode', switchToDark: 'Switch to dark mode'
    },
    preferences: {
      title: 'Preferences', appearance: 'Appearance', layout: 'Layout', general: 'General', theme: 'Theme',
      light: 'Light', dark: 'Dark', followSystem: 'System', builtinTheme: 'Built-in themes', radius: 'Radius',
      fontSize: 'Font size', fontSizeHint: 'Adjust the global font size with a live preview', sidebar: 'Sidebar',
      layoutMode: 'Layout mode', contentFullscreen: 'Content fullscreen', exitFullscreen: 'Exit content fullscreen',
      showSidebar: 'Show sidebar', collapseSidebar: 'Collapse sidebar', sidebarDraggable: 'Resizable sidebar',
      sidebarExpandOnHover: 'Expand on hover', sidebarCollapsedShowTitle: 'Show titles when collapsed', sidebarAutoActivateChild: 'Activate first child automatically',
      sidebarButton: 'Trigger button', collapseButton: 'Collapse', fixedButton: 'Floating',
      accordionMenu: 'Accordion menu', sidebarWidth: 'Sidebar width',
      header: 'Header', showHeader: 'Show header', fixedHeader: 'Fixed header', content: 'Content', wide: 'Fluid', boxed: 'Boxed',
      enableTabs: 'Enable tabs', showFooter: 'Show footer', language: 'Language', languageHint: 'Choose the interface language',
      dynamicTitle: 'Dynamic title', storageHint: 'Preferences are stored in this browser and apply only to the current admin app.',
      copy: 'Copy preferences', reset: 'Reset preferences', copySuccess: 'Preferences copied', copyFailed: 'Copy failed. Check browser permissions.',
      resetSuccess: 'Default preferences restored',
      darkMode: 'Dark mode', navLayoutMode: 'Navigation layout', menuTheme: 'Menu theme', interfaceFeatures: 'Interface features',
      splitMenu: 'Split menu', fixedExpandMenu: 'Keep active menus expanded', closeMenuOnRouteChange: 'Close menus on route change',
      menuSearch: 'Menu search', fixedSidebar: 'Fixed sidebar', autoCloseTabsOnFold: 'Close inactive tabs when folded',
      layoutOptions: 'Layout options', mixedTrigger: 'Mixed menu trigger', click: 'Click', hover: 'Hover',
      headerMenuAlign: 'Header menu alignment', center: 'Center', right: 'Right', sidebarButtonPosition: 'Sidebar collapse button position',
      top: 'Top', bottom: 'Bottom', contentWidth: 'Content width', autoLock: 'Auto lock', noAutoLock: 'Disabled',
      minutes: 'minutes', interfaceDisplay: 'Interface display', breadcrumb: 'Breadcrumb', breadcrumbIcon: 'Breadcrumb icons',
      locked: 'Screen locked', lockedHint: 'The screen locked after inactivity. Click the button to continue.', unlock: 'Unlock',
      layoutModes: {
        vertical: 'Vertical', doubleColumn: 'Double column', horizontal: 'Horizontal',
        sidebarNav: 'Sidebar nav', mixedVertical: 'Mixed vertical', mixedDoubleColumn: 'Mixed double column'
      },
      colors: { default: 'Default', violet: 'Violet', pink: 'Pink', amber: 'Amber', cyan: 'Cyan', green: 'Green', slate: 'Slate', orange: 'Orange', red: 'Rose' }
    },
    tabs: {
      refresh: 'Refresh', closeCurrent: 'Close current', closeOthers: 'Close others', closeLeft: 'Close left', closeRight: 'Close right',
      maximize: 'Tab actions', fullscreen: 'Enter fullscreen', exitFullscreen: 'Exit fullscreen'
    },
    table: {
      keyword: 'Keyword search', filter: 'Filters', relation: 'Condition relation', and: 'AND', or: 'OR',
      combineHint: 'Combine conditions using the selected relation', addFilter: 'Add filter', noFilters: 'No additional filters',
      clear: 'Clear conditions', apply: 'Apply', import: 'Import', export: 'Export', columnSettings: 'Column settings',
      show: 'Show', name: 'Name', width: 'Width', sort: 'Order', fixed: 'Pin'
    },
    selectTable: {
      placeholder: 'Select', searchPlaceholder: 'Search by keyword', noData: 'No matching records',
      clearSelected: 'Clear selected', selectPage: 'Select current page', selectedCount: '{count} selected', loadFailed: 'Failed to load. Please try again.'
    },
    filter: {
      field: 'Field', Equal: 'Equals', NotEqual: 'Not equal', Contains: 'Contains', NotContains: 'Does not contain',
      StartsWith: 'Starts with', EndsWith: 'Ends with', GreaterThan: 'Greater than', GreaterThanOrEqual: 'Greater than or equal',
      LessThan: 'Less than', LessThanOrEqual: 'Less than or equal', Range: 'Number range', DateRange: 'Date range',
      Any: 'In', NotAny: 'Not in', to: 'to', startDate: 'Start date', endDate: 'End date',
      min: 'Minimum', max: 'Maximum', multiSelect: 'Select multiple', commaSeparated: 'Comma-separated, e.g. 1,2,3',
      select: 'Select', selectDate: 'Select date', number: 'Number', value: 'Filter value', yes: 'Yes', no: 'No',
      deleteGroup: 'Delete group', addCondition: 'Add condition', addGroup: 'Add group',
      today: 'Today', last7Days: 'Last 7 days', last30Days: 'Last 30 days'
    },
    scheduledTask: {
      task: 'Task', commonPresets: 'Presets', cronUpdated: 'Cron updated and the schedule has been recalculated', cronRequired: 'Enter a Cron expression',
      cronPlaceholder: 'e.g. 0 */5 * * * *', cronHint: '6 fields: second minute hour day month weekday. Examples:',
      everyMinute: 'Every minute', every5Minutes: 'Every 5 minutes', everyHour: 'Every hour', dailyAtThree: 'Daily at 03:00 (UTC)',
      pageTip: 'Task actions are built into the backend. You can only edit the Cron expression (6 fields: second minute hour day month weekday) and view execution history. Schedules use UTC; times on this page use your browser’s local timezone.'
    },
    logDetail: {
      title: 'Operation log details', logId: 'Log ID', account: 'Account', requestMethod: 'Request method',
      responseStatus: 'Response status', requestPath: 'Request path', duration: 'Duration', clientIp: 'Client IP', operationTime: 'Operation time',
      query: 'Query parameters', requestBody: 'Request body', responseBody: 'Response body',
      platform: 'Platform', doubleClickHint: 'Double-click a log row to view full details', recordNotFound: 'The corresponding log record was not found', switchFailed: 'Could not switch logs. Please try again'
    },
    errorDetail: {
      title: 'System error details', logId: 'Log ID', level: 'Level', method: 'Request method', status: 'Response status',
      path: 'Request path', ip: 'Client IP', time: 'Occurred at', summary: 'Error summary', detail: 'Exception and stack trace',
      view: 'View details', doubleClickHint: 'Double-click an error row to view the full exception and stack trace', copy: 'Copy details',
      copied: 'Error details copied', copyFailed: 'Could not copy. Select the text and copy it manually.'
    },
    tableSettings: {
      title: 'Table settings', size: 'Size', style: 'Style', large: 'Large', medium: 'Medium', small: 'Small',
      border: 'Borders', striped: 'Striped', refresh: 'Refresh', importData: 'Import data',
      importHint: 'Download the template, fill in the CSV file, and upload it to import.', downloadTemplate: 'Download import template',
      chooseFile: 'Choose file', noFile: 'No file selected', parsedRows: '{count} rows parsed', startImport: 'Start import',
      exportSuccess: '{count} rows exported', noImportData: 'No importable data found in the file', parseFailed: 'Could not parse the file',
      importResult: 'Import complete: {success} succeeded, {failed} failed', imported: '{count} rows imported', parsedSuccess: '{count} rows parsed',
      resetColumnSuccess: 'Default column settings restored'
    },
    auth: {
      sessionExpired: 'Session expired', permissionDenied: 'Permission denied',
      expiredDescription: 'Your session has expired. Sign in again?',
      deniedDescription: 'Your account does not have permission. Sign in again?',
      relogin: 'Sign in again', stay: 'Stay on this page', wrongCredentials: 'Invalid username or password',
      noPermission: 'You do not have permission to access this resource', requestFailed: 'Request failed',
      loginHeadline: 'A ready-to-use admin management system', loginDescription: 'Enter your account details to get started.', loginFooter: 'Secure · Stable · Efficient',
      platformPoint1: 'Unified platform console for users and permissions', platformPoint2: 'Fine-grained user, role and permission control',
      platformPoint3: 'Centralized platform menus and navigation'
    },
    menus: {
      platform_dashboard: 'Dashboard', platform_users: 'Users',
      platform_roles: 'Roles', platform_orgs: 'Departments', platform_menus: 'Menus',
      platform_scheduled_tasks: 'Scheduled Tasks', platform_login_logs: 'Login Logs',
      platform_operation_logs: 'Operation Logs', platform_error_logs: 'Error Logs',
      platform_settings: 'System Settings', platform_files: 'Files', platform_cache_test: 'Cache Test', platform_dictionaries: 'Data Dictionary', platform_translations: 'Translations',
      platform_access_group: 'Users & Permissions',
      platform_system_group: 'System Configuration', platform_audit_group: 'Audit Logs',
      platform_message_group: 'Message Management', platform_message_center: 'Inbox',
      platform_message_announcements: 'Send Message', platform_message_templates: 'Templates',
      platform_message_deliveries: 'Send Records',
    },
    message: {
      title: 'Title', content: 'Content', level: 'Level', channels: 'Channels',
      channelInapp: 'In-app', channelMiniapp: 'Mini Program Subscribe', recipient: 'Recipients', recipientType: 'Recipient type',
      recipientAll: 'All users', recipientRole: 'By role', recipientOrg: 'By department', recipientUsers: 'Specific people',
      selectRecipient: 'Select recipients', includeChildren: 'Include sub-departments',
      recipientHelp: 'All users targets every enabled account. For role/department/specific people, pick objects below. Departments can include sub-departments.',
      recipientGroupPlatform: 'Platform users',
      openidBound: 'openid bound',
      openidUnbound: 'no openid',
      miniappChannelHint: 'Mini Program subscribe messages are sent to a specific user by openid; only users with a bound openid are delivered. Unbound recipients are marked failed in send records.',
      miniappTemplate: 'Mini Program template',
      miniappTemplatePlaceholder: 'Pick the WeChat subscribe template for this send (empty = channel default)',
      expiresAt: 'Expires at', expiresAtPlaceholder: 'Leave empty to keep it valid indefinitely',
      publishAnnouncement: 'Send message', publishResultTitle: 'Send result',
      resultMessageId: 'Message ID', resultRecipientCount: 'Recipients', resultDeliveryCount: 'Delivery tasks', resultCreatedAt: 'Sent at',
      revoke: 'Revoke message', revokeSuccess: 'Message revoked',
      announcementSuccessWithDelivery: 'Sent: {count} recipients, {deliveries} delivery tasks created',
      inAppOnly: 'Sent: {count} recipients (in-app only, no external delivery tasks)',
      titleRequired: 'Please enter the message title', contentRequired: 'Please enter the message content',
      channelsRequired: 'Select at least one channel', recipientRequired: 'Please select recipients',
      template: 'Template', templatePlaceholder: 'Optional — pick one to prefill title and content',
      templateApplied: 'Template “{name}” applied; placeholders rendered with variables',
      variables: 'Template variables (JSON)', variablesPlaceholder: "{'{'}\"name\":\"John\",\"orderNo\":\"A1001\"{'}'}",
      variablesInvalid: 'Template variables must be a valid JSON object',
      jumpUrl: 'Jump URL', jumpUrlPlaceholder: 'e.g. /message-center or https://…, opened when the message is clicked',
      sendMessage: 'Send',
      markAllRead: 'Mark all read', markRead: 'Mark as read', markReadSuccess: 'Marked as read', markAllReadSuccess: 'All messages marked as read',
      readStatus: 'Read status', all: 'All', unread: 'Unread', read: 'Read',
      category: 'Category', category_system: 'System', category_announcement: 'Announcement', category_todo: 'To-do',
      level_info: 'Info', level_warning: 'Warning', level_critical: 'Critical',
      view: 'View', hide: 'Hide', hideConfirm: 'Hide this message? It will only be hidden for the current account.',
      detail: 'Message detail', sender: 'Sender', time: 'Time', bizType: 'Business type', openRelated: 'Open related page',
      recentMonth: 'Last 30 days',
      createTemplate: 'New template', editTemplate: 'Edit template',
      templateName: 'Template name', templateCode: 'Template code', titleTemplate: 'Title template', contentTemplate: 'Content template',
      defaultChannels: 'Default channels', enabled: 'Enabled', updatedAt: 'Updated at',
      templateHint: 'Use single braces for placeholders, e.g. {example}; unknown variables are kept as-is.',
      templateCodeRequired: 'Please enter the template code', templateNameRequired: 'Please enter the template name',
      titleTemplateRequired: 'Please enter the title template', contentTemplateRequired: 'Please enter the content template',
      deleteTemplateConfirm: 'Delete template “{name}”? This cannot be undone.',
      deliveryStatus: 'Delivery status', channel: 'Channel', attempts: 'Attempts', lastError: 'Last error',
      delivery_pending: 'Pending', delivery_sending: 'Sending', delivery_retry: 'Waiting retry',
      delivery_success: 'Success', delivery_failed: 'Failed', delivery_skipped: 'Skipped',
      viewLogs: 'Attempt logs', retry: 'Retry', retryConfirm: 'Retry the failed task “{title}”?', retrySuccess: 'Retry submitted; current status: {status}',
      deliveryLogs: 'Delivery attempt logs', attemptNo: 'Attempt', httpStatus: 'HTTP status', durationMs: 'Duration (ms)',
      errorCode: 'Error code', errorMessage: 'Error message', requestPreview: 'Request preview', responsePreview: 'Response preview',
      bellTitle: 'Messages', bellUnread: '{count} unread', bellViewAll: 'View all messages', bellEmpty: 'No unread messages',
      bellNewMessage: 'New message', bellConnectionLost: 'Realtime connection lost, reconnecting…'
    },
    dashboard: {
      greeting: 'Hello, {name}', admin: 'Administrator',
      platformWelcome: 'Welcome back. Manage platform users, roles, permissions and menus here.',
      currentRole: 'Current role', userCount: 'Users', roleCount: 'Roles', platformUsers: 'Platform users',
      shortcuts: 'Quick links', shortcutsHint: 'Jump to frequently used features', overview: 'System overview',
      loginAccount: 'Sign-in account', loginAccounts: 'Accounts that can sign in',
      permissionGroups: 'Permission groups',
      usersDesc: 'Maintain platform accounts and roles', rolesDesc: 'Assign menus and button permissions',
      menusDesc: 'Configure platform navigation', noRoles: 'No roles assigned',
      platformTip: 'The platform console centrally maintains platform users, roles and global menus.'
    },
    profile: {
      title: 'Profile', basic: 'Basic settings', security: 'Security', password: 'Change password', notifications: 'Notifications',
      currentPassword: 'Current password', newPassword: 'New password', confirmPassword: 'Confirm new password', changePassword: 'Update password',
      currentPasswordRequired: 'Enter your current password', newPasswordRequired: 'Enter a new password', confirmPasswordRequired: 'Confirm your new password',
      passwordLength: 'The new password must be 6–255 characters', samePassword: 'The new password must differ from the current password',
      passwordMismatch: 'The new passwords do not match', passwordChanged: 'Password updated. Sign in again with your new password.',
      account: 'Account information', accountHint: 'Update the signed-in account profile', username: 'Username', name: 'Full name', email: 'Email', phone: 'Phone',
      avatar: 'Avatar', uploadAvatar: 'Upload avatar', removeAvatar: 'Remove avatar', avatarHint: 'PNG, JPG or WebP; automatically cropped and resized to 256×256.',
      nameLength: 'Full name must not exceed 21 characters', emailInvalid: 'Enter a valid email address', phoneLength: 'Phone must not exceed 20 characters',
      avatarInvalid: 'Choose a valid PNG, JPG or WebP image', avatarTooLarge: 'Image must not exceed 5MB', profileSaved: 'Profile saved',
      userId: 'User ID', roles: 'Roles', accountStatus: 'Account status', noRoles: 'No roles assigned',
      securityHint: 'Account status and assigned roles', passwordHint: 'Set a new password for this account. You will need to sign in again after the change.',
      platformNotificationHint: 'Platform announcements and system messages appear in the notification menu.'
    },
    settings: {
      title: 'System Settings',
      description: 'Each tab contains one independent settings block. Changes apply immediately.',
      effective: 'Effective configuration', payment: 'Payment', miniapp: 'Mini Program',
      paymentEnabled: 'Enable payments', provider: 'Payment provider', notifyUrl: 'Payment callback URL',
      paymentProvider: 'Payment provider', paymentProviderWechat: 'WeChat Pay (V3)',
      paymentHint: 'For WeChat Pay V3 orders, AppID (appid), merchant ID (mchid), description and notify URL (notify_url) are configured here. out_trade_no, amount.total (in cents) and payer.openid are generated automatically at checkout. The notify URL must be a publicly reachable HTTPS URL. The APIv3 key and merchant private key are encrypted on the server; leave a secret field blank to keep the saved value.',
      wxAppId: 'Official Account / Mini Program AppID', wxAppIdPlaceholder: 'Unique app ID from the WeChat Open Platform or Official Account Platform; must be bound to the merchant ID',
      wxMchId: 'WeChat Pay merchant ID', wxMchIdPlaceholder: 'Unique merchant ID assigned by WeChat Pay, e.g. 1600000000',
      wxApiV3Secret: 'APIv3 key', wxApiV3SecretPlaceholder: 'The 32-character APIv3 key set in the WeChat Pay merchant platform',
      wxMchCertSerial: 'Merchant certificate serial number', wxMchCertSerialPlaceholder: 'Serial number of the merchant API certificate (apiclient_cert.pem)',
      wxPrivateKey: 'Merchant API private key', wxPrivateKeyPlaceholder: 'Paste the full PEM content of apiclient_key.pem, including the -----BEGIN PRIVATE KEY----- and -----END PRIVATE KEY----- lines',
      wxNotifyUrlPlaceholder: 'https://your-domain.com/platform/public/pay/notify',
      wxPayScene: 'Payment scene', wxPaySceneJsapi: 'JSAPI (in Official Account / Mini Program)', wxPaySceneNative: 'NATIVE (QR code payment)', wxPaySceneH5: 'H5 (mobile browser)',
      wxDescription: 'Default product description', wxDescriptionPlaceholder: 'Shown on the WeChat Pay receipt; must reflect the product and be no longer than 127 characters',
      miniappEnabled: 'Enable Mini Program', appId: 'Mini Program AppID', appSecret: 'Mini Program AppSecret',
      jsonConfig: 'Advanced configuration (JSON)', saved: 'Settings saved',
      invalidJson: 'Extra configuration must be a valid JSON object',
      'message-push': 'Message Push', wecom: 'WeCom', dingtalk: 'DingTalk', sms: 'SMS',
      messageSecretHint: 'Secrets and WebHooks are masked. Leave secret fields blank to keep existing credentials. Saves submit only actual overrides.',
      secretConfigured: 'Configured; leave blank to keep the existing value', formNotReady: 'The settings form is not ready yet. Please try again.',
      enabled: 'Enable channel', webhook: 'Bot WebHook', signSecret: 'DingTalk signing secret', secretPlaceholder: 'Leave blank to keep the existing secret',
      signName: 'SMS signature', templateCode: 'SMS template code', testSuccess: 'Channel test succeeded',
      testChannel: 'Test channel', testFailed: 'Channel test failed', testChannelHint: 'The test uses the saved channel configuration; unsaved changes are not submitted.',
      aliyun: 'Alibaba Cloud', tencent: 'Tencent Cloud',
      miniappSubscribe: 'Mini Program Subscribe',
      miniappAppId: 'Mini Program AppID', miniappAppSecret: 'Mini Program AppSecret',
      miniappTemplateId: 'Subscribe template ID', miniappTemplateIdPlaceholder: 'Template ID from the WeChat MP console, e.g. xxxxxxxxx',
      miniappPage: 'Landing page', miniappPagePlaceholder: 'Optional, e.g. pages/message/detail?id=MESSAGE_ID; empty opens the Mini Program home',
      miniappState: 'Mini Program version', miniappStateFormal: 'Release (formal)', miniappStateTrial: 'Trial (trial)', miniappStateDeveloper: 'Develop (developer)',
      miniappFieldMap: 'Template field map (JSON)', miniappFieldMapPlaceholder: 'Optional, business variable -> template key, e.g. title->thing1, content->thing2; defaults apply when empty',
      miniappFieldMapInvalid: 'The template field map must be a valid JSON object',
      miniappTemplates: 'Subscribe templates',
      miniappTemplateIndex: 'Template {n}',
      miniappTemplateEnabled: 'Enabled',
      miniappTemplateDefault: 'Default',
      miniappTemplateDelete: 'Delete',
      miniappTemplateName: 'Template name',
      miniappTemplateNamePlaceholder: 'e.g. Order completed',
      miniappTemplateCode: 'Template code',
      miniappTemplateCodePlaceholder: 'English key, e.g. order_done; selected when publishing',
      miniappTemplateStateInherit: 'Leave empty to use the channel default version',
      miniappTemplateAdd: 'Add template',
      miniappTemplateEmpty: 'No templates yet. Click Add template; legacy single-template config is migrated to a default row on first open.',
      miniappTemplateCodeRequired: 'Template code and WeChat template ID are required',
      miniappTemplateCodeDuplicate: 'Duplicate template code: {code}',
      miniappHint: "Subscribe messages are sent to a specific user by openid. Maintain the user's Mini Program openid in Platform Users and ensure the user granted subscription in the Mini Program. The test button only validates configuration.",
      storage: 'Object Storage', storageEnabled: 'Enable file uploads', storageProvider: 'Storage provider',
      storageHint: 'Permanent credentials are encrypted on the server only. Browsers upload directly to the private bucket with temporary signed requests.',
      maxFileSize: 'Maximum file size', multipartThreshold: 'Multipart threshold', partSize: 'Part size',
      pathStyle: 'Path-style addressing', endpoint: 'Endpoint', bucket: 'Bucket',
      testStorage: 'Test storage connection', storageTestHint: 'The test uses saved settings and uploads, verifies, then deletes one tiny temporary object.',
      storageThresholdInvalid: 'The multipart threshold cannot exceed the maximum file size', storageProviderRequired: 'Complete the endpoint, bucket, region and credentials for the selected provider',
    },
    file: {
      title: 'File Management', description: 'Upload, preview, download and manage private files within your permissions.',
      refresh: 'Refresh', selectFiles: 'Select files', uploadHint: 'Batch uploads are supported. Large files are split automatically and failed sessions are kept for resuming.',
      statusWaiting: 'Waiting', statusHashing: 'Calculating checksum', statusUploading: 'Uploading',
      statusCompleted: 'Completed', statusFailed: 'Failed', statusCancelled: 'Cancelled',
      invalidFile: '{name} is empty or its type is not supported', uploadFailed: 'Upload failed. Please retry.', retry: 'Retry', cancel: 'Cancel', remove: 'Remove',
      allProviders: 'All providers', allMimes: 'All MIME types', allStatuses: 'All statuses',
      mimeImage: 'Image', mimeText: 'Text', mimeAudio: 'Audio', mimeVideo: 'Video', mimeOffice: 'Office', mimeOther: 'File',
      name: 'File name', size: 'Size', mime: 'MIME type',
      provider: 'Provider', status: 'Status', createdAt: 'Uploaded at', actions: 'Actions',
      empty: 'No files found', searchPlaceholder: 'Search by file name', preview: 'Preview', previewUnavailable: 'Online preview is not available for this file', previewFailed: 'Preview failed. Please try again.',
      download: 'Download', downloadFailed: 'Download failed. Please try again.', copyLink: 'Copy temporary link', linkCopied: 'Temporary link copied', copyFailed: 'Copy failed. Check browser permissions.',
      rename: 'Rename', renameHint: 'Enter a new file name', nameRequired: 'File name is required', renameSuccess: 'File renamed',
      delete: 'Delete file', deleteConfirm: 'Delete “{name}”? This action cannot be undone.', deleteSuccess: 'File deleted', actionFailed: 'Action failed. Please try again.',
      cancelConfirm: 'Cancel this upload? Cloud parts and temporary objects will be cleaned up.', cancelSuccess: 'Upload cancelled',
      resumeTitle: 'Resume upload', resume: 'Resume', resumeHint: 'Select the exact same file. Size and SHA-256 are verified and only missing parts are uploaded.',
      chooseSameFile: 'Select original file', resumeSuccess: 'Upload completed'
    },
    image: {
      empty: 'No image', select: 'Select image', change: 'Change image', remove: 'Remove',
      hint: 'JPG, PNG, WebP or BMP, up to {size} MiB. Crop before uploading.',
      invalidImage: 'Only JPG, PNG, WebP and BMP images are supported', tooLarge: 'Image must be smaller than {size}',
      cropTitle: 'Crop image', cropHint: 'Drag the crop box to keep the area you need. Upload starts after confirming.', ratioFree: 'Free',
      confirmCrop: 'Crop and upload', cancelCrop: 'Cancel', cropFailed: 'Crop failed. Please choose the image again.',
      uploading: 'Uploading {progress}%', uploadFailed: 'Image upload failed', retry: 'Retry',
      existing: 'Uploaded. Click "Change image" to re-crop', previewFailed: 'Failed to load the image. Please refresh.'
    },
    dictionary: {
      title: 'Global Data Dictionary', description: 'Maintained centrally by the platform.',
      types: 'Dictionary types', items: 'Dictionary items', typeCode: 'Type code', typeName: 'Type name', typeDescription: 'Description',
      itemCount: 'Item count', value: 'Value', label: 'Label', tagType: 'Tag style', extra: 'Extra information (JSON)',
      sort: 'Sort order', createType: 'Create type', editType: 'Edit type', createItem: 'Create item', editItem: 'Edit item',
      selectType: 'Select dictionary type', keyword: 'Search code or name', readOnly: 'Maintained centrally by the platform.',
      required: 'Please complete all required fields', deleteTypeConfirm: 'Delete type “{code}” and all its items?',
      deleteItemConfirm: 'Delete item “{value}”?'
    },
    translation: {
      title: 'Translations', description: 'Response messages are stored in the database and served from cache. Missing entries are registered automatically and translated by AI when configured.',
      total: 'Entries', enabled: 'Enabled', cached: 'Cached', pending: 'Pending', translated: 'Translated', failed: 'Failed',
      serviceStatus: 'AI translation service', autoTranslate: 'Auto translation', providerReady: 'Provider configured', providerMissing: 'Provider not configured',
      baseUrl: 'Base URL', model: 'Model', timeout: 'Timeout', create: 'Create translation', edit: 'Edit translation',
      sourceText: 'Chinese source', sourcePlaceholder: "e.g. 账号已锁定，请 {'{'}{'}'} 分钟后重试", translatedText: 'English translation',
      translatedPlaceholder: 'Leave blank for AI or manual translation later', targetLanguage: 'Target language', status: 'Status',
      provider: 'Source', lastError: 'Last error', createdAt: 'Created at', updatedAt: 'Updated at', actions: 'Actions',
      aiTranslate: 'AI translate', batchTranslate: 'Translate pending entries', refreshCache: 'Refresh cache',
      cacheRefreshed: 'Cache refreshed', translationComplete: 'Translation completed', batchResult: 'Batch complete: {translated} succeeded, {failed} failed',
      deleteConfirm: 'Delete translation “{source}”? It will be registered again the next time this message appears.', requiredSource: 'Enter the Chinese source text',
      templateHint: "Use {'{'}{'}'} placeholders for dynamic messages, for example: 账号已锁定，请 {'{'}{'}'} 分钟后重试。", manualHint: 'A blank translation remains pending. A manual translation applies immediately.',
      autoHint: 'Automatic translation requires I18N_AUTO_TRANSLATE plus an API key, base URL and model.', disabledHint: 'Disabled entries do not use database translations or trigger automatic translation.',
      allStatuses: 'All statuses', allEnabled: 'All states', enabledOnly: 'Enabled only', disabledOnly: 'Disabled only',
      searchSource: 'Search source or translation', filterStatus: 'Translation status', filterEnabled: 'Enabled state',
      pendingStatus: 'Pending', translatedStatus: 'Translated', failedStatus: 'Failed',
      providerManual: 'Manual', providerAi: 'AI', providerNone: 'Not translated', noError: 'None', seconds: 's'
    }
  }
}

const tableEnglish: Record<string, string> = {
  '用户名': 'Username', '邮箱': 'Email', '手机号': 'Phone', '姓名': 'Name', '部门': 'Department',
  '角色': 'Role', '登录状态': 'Login status', '创建时间': 'Created at', '操作': 'Actions',
  '部门名称': 'Department name', '部门编码': 'Department code', '性质': 'Nature', '排序': 'Order',
  '备注': 'Notes', '上级部门': 'Parent department', '角色名称': 'Role name', '角色编码': 'Role code',
  '描述': 'Description', '数据权限': 'Data scope',
  '状态': 'Status',
  '菜单名称': 'Menu name', '类型': 'Type',
  '菜单编码': 'Menu code', '权限标识': 'Permission code', '路由路径': 'Route path', '任务名称': 'Task name',
  '编码': 'Code', '说明': 'Description', '最近结果': 'Last result', '最近执行': 'Last run', '下次执行': 'Next run',
  '结果': 'Result', '开始时间': 'Started at', '结束时间': 'Finished at', '耗时(ms)': 'Duration (ms)', '信息': 'Message',
  '账号': 'Account', '浏览器': 'Browser', '操作系统': 'OS', '时间': 'Time', '方法': 'Method',
  '路径': 'Path', '接口描述': 'API description', '操作摘要': 'Summary', '入参': 'Request', '返回': 'Response',
  '级别': 'Level', '摘要': 'Summary', '详情': 'Details', '启用': 'Enabled', '停用': 'Disabled',
  '成功': 'Success', '失败': 'Failed', '已存在': 'Present', '缺失': 'Missing',
  '未绑定策略': 'No strategy',
  '模板名称': 'Template name', '模板编码': 'Template code', '分类': 'Category', '更新时间': 'Updated at'
}

/** 兼容尚未迁移为翻译键的列表页列名与枚举标签；读取 locale 以支持即时切换。 */
export function translateTableText(text: string): string {
  return locale.value === 'en' ? (tableEnglish[text] || text) : text
}

function initialLocale(): AppLocale {
  const stored = localStorage.getItem('app_locale')
  if (stored === 'en' || stored === 'zh-CN') return stored
  return navigator.language.toLowerCase().startsWith('en') ? 'en' : 'zh-CN'
}

export const locale = ref<AppLocale>(initialLocale())
export const elementLocale = computed(() => (locale.value === 'en' ? en : zhCn))

export const i18n = createI18n({
  legacy: false,
  locale: locale.value,
  fallbackLocale: 'zh-CN',
  messages
})

export function t(key: string, params?: Record<string, unknown>): string {
  return params ? i18n.global.t(key, params) : i18n.global.t(key)
}

export function setLocale(value: AppLocale): void {
  locale.value = value
  i18n.global.locale.value = value
  localStorage.setItem('app_locale', value)
  document.documentElement.lang = value
}

export function menuLabel(code: string, fallback: string): string {
  return i18n.global.te(`menus.${code}`) ? t(`menus.${code}`) : fallback
}

const serverEnglish: Record<string, string> = {
  '账号或密码错误': 'Invalid username or password',
  '未授权或登录已失效，请重新登录': 'Unauthorized or session expired. Please sign in again.',
  '无权访问该资源': 'You do not have permission to access this resource',
  '请求失败': 'Request failed',
  '服务器内部错误，请稍后重试': 'Internal server error. Please try again later.',
  '接口不存在': 'API endpoint not found',
  '设置已保存': 'Settings saved',
  '请选择导入文件': 'Choose an import file',
  '导入文件的表头与模板不一致，请先下载模板填写': 'The file headers do not match the template. Download the template and fill it in first.'
}

/** 后端未启用 I18N 时，前端仍将常见消息映射为当前语言。 */
export function translateServerMessage(message: string): string {
  return locale.value === 'en' ? (serverEnglish[message] || message) : message
}
