import request from '../../request'

/**
 * 消息中心 API（全部 /api/platform 前缀）。
 * 字段与《消息中心迁移-接口契约》第三节 DTO 一致；后端 serde camelCase，
 * 故查询参数与响应字段均使用 camelCase（与平台其他列表及 DataTable queryArgs 对齐）。
 */

// ==================== 类型定义 ====================

/** 消息列表查询（契约 MessageListQuery；wire 为 camelCase） */
export interface MessageListQuery {
  page?: number
  pageSize?: number
  all?: boolean
  sortBy?: string
  sortOrder?: 'asc' | 'desc' | string
  filters?: string | null
  keyword?: string
  category?: string
  readStatus?: 'read' | 'unread' | string
  createdAtStart?: string
  createdAtEnd?: string
  [key: string]: any
}

/** 收件箱消息视图（契约 MessageView） */
export interface MessageView {
  id: string
  category: string
  level: string
  title: string
  content: string
  sourceType: string
  bizType: string
  bizId: string
  jumpUrl: string
  senderName: string
  status: string
  readAt?: string | null
  hiddenAt?: string | null
  createdAt: string
  publishedAt?: string | null
}

export interface MessagePage {
  items: MessageView[]
  total: number
}

export interface UnreadCountView {
  count: number
}

/** 收件目标（平台后台用户） */
export interface AnnouncementRecipientTarget {
  /** platform=platform_users */
  userType: 'platform' | string
  ids: string[]
}

/** 公告发布收件人选择（契约 AnnouncementRequest.recipient） */
export interface AnnouncementRecipient {
  /** all=全体启用用户；role=按角色；org=按部门；users=指定用户 */
  kind: 'all' | 'role' | 'org' | 'users' | string
  ids: string[]
  includeChildren?: boolean
  /** 跨体系指定收件人；非空时后端优先于 kind/ids */
  targets?: AnnouncementRecipientTarget[]
}

/** 公告收件人选项（供前端多选） */
export interface RecipientOption {
  id: string
  name: string
  phone: string
  openidBound: boolean
}

export interface RecipientOptionsView {
  platform: RecipientOption[]
}

/** 公告发布可选的小程序订阅模板（后端脱敏，不含密钥/字段映射） */
export interface MiniappTemplateOption {
  code: string
  name: string
  templateId: string
  enabled: boolean
  isDefault: boolean
}

/** 公告发布请求（契约 AnnouncementRequest） */
export interface AnnouncementRequest {
  title: string
  content: string
  level: string
  channels: string[]
  /** system=系统通知；announcement=公告；todo=待办 */
  category?: string
  /** 点击消息后的跳转地址 */
  jumpUrl?: string | null
  /** 模板变量：标题/正文里的 {name} 占位符按此渲染 */
  variables?: Record<string, unknown> | null
  /** 小程序订阅消息模板编码（channels 含 miniapp 时生效）；空则用通道默认模板 */
  miniappTemplateCode?: string | null
  recipient: AnnouncementRecipient
  expiresAt?: string | null
}

/** 发布结果（契约 PublishResult） */
export interface PublishResult {
  messageId: string
  recipientCount: number
  deliveryCount: number
  createdAt: string
}

/** 消息模板（契约 TemplateView） */
export interface MessageTemplate {
  id: string
  code: string
  name: string
  category: string
  titleTemplate: string
  contentTemplate: string
  defaultChannels: string[]
  enabled: boolean
  createdAt: string
  updatedAt: string
}

/** 模板新建/编辑请求（契约 TemplateRequest） */
export interface TemplateRequest {
  code: string
  name: string
  category: string
  titleTemplate: string
  contentTemplate: string
  defaultChannels: string[]
  enabled: boolean
}

/** 投递记录查询（契约 DeliveryQuery） */
export interface DeliveryQuery {
  page?: number
  pageSize?: number
  all?: boolean
  keyword?: string
  filters?: string | null
  status?: string
  channel?: string
  createdAtStart?: string
  createdAtEnd?: string
  [key: string]: any
}

/** 投递任务视图（契约 DeliveryView） */
export interface DeliveryView {
  id: string
  messageId: string
  recipientId: string
  channel: string
  status: string
  attempts: number
  nextRetryAt?: string | null
  lastError: string
  providerMessageId: string
  sentAt?: string | null
  createdAt: string
  updatedAt: string
  title: string
}

export interface DeliveryPage {
  items: DeliveryView[]
  total: number
}

/** 投递尝试日志（契约 DeliveryLogView） */
export interface DeliveryLogView {
  id: string
  attemptNo: number
  status: string
  httpStatus?: number | null
  providerMessageId: string
  errorCode: string
  errorMessage: string
  durationMs: number
  requestPreview: string
  responsePreview: string
  createdAt: string
}

/** 重试结果（契约 RetryResult） */
export interface RetryResult {
  taskId: string
  status: string
}

/** 通道测试请求（契约 TestChannelRequest） */
export interface TestChannelRequest {
  config?: Record<string, any>
  recipient?: string
}

/** 通道测试结果（契约 ChannelTestResult） */
export interface ChannelTestResult {
  channel: string
  success: boolean
  message: string
  testedAt: string
}

/** WS 票据（契约 MessageTicketView） */
export interface MessageTicketView {
  ticket: string
  expiresInSeconds: number
}

// ==================== 2.1 收件箱（登录即可用，不挂权限码） ====================

/** 当前用户消息列表（分页） */
export const getMessages = (params?: MessageListQuery) =>
  request.get<MessagePage>('/messages', { params })

/** 未读数 */
export const getUnreadCount = () =>
  request.get<UnreadCountView>('/messages/unread-count')

/** 消息详情（读时服务端自动置已读） */
export const getMessage = (id: string) =>
  request.get<MessageView>(`/messages/${id}`)

/** 单条已读 */
export const markMessageRead = (id: string) =>
  request.post<void>(`/messages/${id}/read`)

/** 全部已读，返回影响条数 */
export const markAllMessagesRead = (data: { createdAtStart?: string; createdAtEnd?: string } = {}) =>
  request.post<number>('/messages/read-all', data)

/** 隐藏（只对本人） */
export const hideMessage = (id: string) =>
  request.delete<void>(`/messages/${id}`)

// ==================== 2.2 发布 / 管理（需要权限码） ====================

/** 公告收件人选项（平台后台用户） */
export const getRecipientOptions = () =>
  request.get<RecipientOptionsView>('/messages/recipient-options')

/** 公告可选小程序订阅模板（message:announcement） */
export const getMiniappTemplates = () =>
  request.get<MiniappTemplateOption[]>('/messages/miniapp-templates')

/** 发布公告，返回 PublishResult */
export const publishAnnouncement = (data: AnnouncementRequest) =>
  request.post<PublishResult>('/messages/announcements', data)

/** 撤回公告（message:announcement） */
export const revokeMessage = (id: string) =>
  request.post<void>(`/messages/${id}/revoke`)

/** 模板列表（message:template） */
export const getMessageTemplates = () =>
  request.get<MessageTemplate[]>('/message-templates')

/** 新建模板（message:template） */
export const createMessageTemplate = (data: TemplateRequest) =>
  request.post<MessageTemplate>('/message-templates', data)

/** 修改模板（message:template） */
export const updateMessageTemplate = (id: string, data: TemplateRequest) =>
  request.put<MessageTemplate>(`/message-templates/${id}`, data)

/** 删除模板（message:template） */
export const deleteMessageTemplate = (id: string) =>
  request.delete<void>(`/message-templates/${id}`)

/** 投递记录分页（message:delivery） */
export const getMessageDeliveries = (params?: DeliveryQuery) =>
  request.get<DeliveryPage>('/message-deliveries', { params })

/** 某任务尝试日志（message:delivery） */
export const getDeliveryLogs = (id: string) =>
  request.get<DeliveryLogView[]>(`/message-deliveries/${id}/logs`)

/** 失败任务重试（message:delivery） */
export const retryDelivery = (id: string) =>
  request.post<RetryResult>(`/message-deliveries/${id}/retry`)

/** 推送通道连通性测试（platform_settings:edit） */
export const testMessageChannel = (channel: string, data: TestChannelRequest = {}) =>
  request.post<ChannelTestResult>(`/message-push-configs/${channel}/test`, data)

// ==================== 2.3 实时 WebSocket 票据 ====================

/** 换取一次性 WS 票据（登录即可用） */
export const createMessageWsTicket = () =>
  request.post<MessageTicketView>('/message-ws-tickets')
