import { createMessageWsTicket } from './modules/base/message'
import { getToken } from '../store/auth'

/**
 * 消息中心实时客户端（契约 2.3）。
 *
 * 握手：POST /api/platform/message-ws-tickets 换一次性票据，
 * 再 new WebSocket(url, ['platform-message', ticket])；票据只走子协议，不进 URL。
 *
 * 能力：
 * - 指数退避重连（1s 起，上限 30s，带随机抖动）；
 * - document.visibilitychange 回到前台时：OPEN 则立即 resync，否则清定时器重连；
 * - token 变化（platform-auth-token-changed 事件）时关闭旧连接并以新票据重连；
 * - 按 eventId 去重，缺失时回退 `type:messageId:createdAt`；
 * - 处理 connected / heartbeat / resync.requested / message.created /
 *   message.read / message.read_all / message.revoked；
 * - resync.requested 与每次重连成功（onopen）都触发 onSync，由调用方重新拉未读数。
 */

export interface MessageRealtimeEvent {
  type: string
  eventId?: string
  messageId?: string
  createdAt?: string
  title?: string
  category?: string
  level?: string
  unreadCount?: number
  [key: string]: any
}

export interface MessageRealtimeOptions {
  /** 业务数据帧（已去重） */
  onEvent: (event: MessageRealtimeEvent) => void
  /** 状态可能过期：重连成功 / 收到 resync.requested / 回前台时触发，调用方应重拉未读数 */
  onSync: () => void
  /** 连接状态变化 */
  onState?: (connected: boolean) => void
}

/** token 变化事件名（store/auth.ts setToken 时派发） */
export const MESSAGE_TOKEN_CHANGED_EVENT = 'platform-auth-token-changed'

const WS_PATH = '/api/platform/messages/ws'
const WS_PROTOCOL = 'platform-message'
const PING_INTERVAL_MS = 25_000

function websocketUrl(): string {
  const url = new URL(WS_PATH, window.location.origin)
  url.protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
  return url.toString()
}

export class MessageRealtimeClient {
  private readonly options: MessageRealtimeOptions
  private socket: WebSocket | null = null
  private reconnectTimer: number | null = null
  private pingTimer: number | null = null
  private readonly seenEvents = new Set<string>()
  private started = false
  private backoff = 0
  private generation = 0

  constructor(options: MessageRealtimeOptions) {
    this.options = options
  }

  start(): void {
    if (this.started) return
    this.started = true
    document.addEventListener('visibilitychange', this.onVisibilityChange)
    window.addEventListener(MESSAGE_TOKEN_CHANGED_EVENT, this.onTokenChanged)
    void this.connect()
  }

  stop(): void {
    this.started = false
    this.generation += 1
    document.removeEventListener('visibilitychange', this.onVisibilityChange)
    window.removeEventListener(MESSAGE_TOKEN_CHANGED_EVENT, this.onTokenChanged)
    this.clearReconnectTimer()
    this.clearPingTimer()
    const socket = this.socket
    this.socket = null
    socket?.close(1000, 'client shutdown')
    this.options.onState?.(false)
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
  }

  private clearPingTimer(): void {
    if (this.pingTimer !== null) {
      window.clearInterval(this.pingTimer)
      this.pingTimer = null
    }
  }

  private readonly onVisibilityChange = () => {
    if (!this.started || document.visibilityState !== 'visible') return
    if (this.socket && this.socket.readyState < WebSocket.CLOSING) {
      // 连接仍在：回前台立即同步一次，补足后台期间遗漏的事件。
      if (this.socket.readyState === WebSocket.OPEN) this.options.onSync()
      return
    }
    this.clearReconnectTimer()
    void this.connect()
  }

  private readonly onTokenChanged = () => {
    if (!this.started) return
    this.clearReconnectTimer()
    this.generation += 1
    this.clearPingTimer()
    const socket = this.socket
    this.socket = null
    socket?.close(1000, 'token changed')
    this.backoff = 0
    void this.connect()
  }

  private async connect(): Promise<void> {
    if (!this.started) return
    const token = getToken()
    if (!token) return
    if (this.socket && this.socket.readyState < WebSocket.CLOSING) return

    const generation = ++this.generation
    this.options.onState?.(false)
    try {
      const ticket = await createMessageWsTicket()
      // 换票期间可能已 stop / 换代 / token 变化，过期结果直接丢弃。
      if (!this.started || generation !== this.generation || getToken() !== token) return
      if (!ticket.ticket || ticket.expiresInSeconds <= 0) throw new Error('认证票已过期')

      const socket = new WebSocket(websocketUrl(), [WS_PROTOCOL, ticket.ticket])
      this.socket = socket

      socket.onopen = () => {
        if (this.socket !== socket || !this.started || generation !== this.generation) return
        this.backoff = 0
        this.options.onState?.(true)
        this.startPing(socket)
        // 连接成功立即同步一次未读数，补足断线期间遗漏的事件。
        this.options.onSync()
      }

      socket.onmessage = (message) => {
        if (this.socket !== socket || generation !== this.generation || typeof message.data !== 'string') return
        try {
          const event = JSON.parse(message.data) as MessageRealtimeEvent
          if (!event || typeof event.type !== 'string') return

          if (event.type === 'resync.requested') {
            this.options.onSync()
            return
          }
          if (event.type === 'connected' || event.type === 'heartbeat') return
          if (!['message.created', 'message.read', 'message.read_all', 'message.revoked'].includes(event.type)) return

          // 去重：优先 eventId，缺失时回退 type:messageId:createdAt。
          const key = event.eventId || [event.type, event.messageId || '', event.createdAt || ''].join(':')
          if (!key || this.seenEvents.has(key)) return
          this.seenEvents.add(key)
          if (this.seenEvents.size > 500) {
            const oldest = this.seenEvents.values().next().value
            if (oldest) this.seenEvents.delete(oldest)
          }
          this.options.onEvent(event)
        } catch {
          // 忽略协议外的帧，不影响现有连接。
        }
      }

      socket.onerror = () => socket.close()
      socket.onclose = (event) => {
        if (this.socket !== socket || generation !== this.generation) return
        this.socket = null
        this.clearPingTimer()
        this.options.onState?.(false)
        // 票据/认证类失败（4001）不再反复换票重连，交由统一拦截器处理。
        if (event.code === 4001) {
          this.stop()
          return
        }
        this.scheduleReconnect()
      }
    } catch (error) {
      if (!this.started || generation !== this.generation || getToken() !== token) return
      const status = (error as { response?: { status?: number } })?.response?.status
      // 认证或授权失败由统一请求拦截器处理，不再反复申请认证票。
      if (status === 401 || status === 403) {
        this.stop()
        return
      }
      this.scheduleReconnect()
    }
  }

  private startPing(socket: WebSocket): void {
    this.clearPingTimer()
    this.pingTimer = window.setInterval(() => {
      if (socket.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: 'ping' }))
      }
    }, PING_INTERVAL_MS)
  }

  private scheduleReconnect(): void {
    if (!this.started || this.reconnectTimer !== null) return
    const delay = Math.min(30_000, 1000 * 2 ** this.backoff) + Math.random() * 1000
    this.backoff = Math.min(this.backoff + 1, 5)
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null
      void this.connect()
    }, delay)
  }
}
