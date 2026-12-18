import type {
  CompleteUploadRequest,
  CreateUploadRequest,
  CreateUploadResponse,
  FileItem,
  FilePage,
  SignedUpload,
  UploadSession,
} from '../types/storage'

export interface FileStorageApi {
  createUpload(data: CreateUploadRequest): Promise<CreateUploadResponse>
  signParts(id: string, partNumbers: number[]): Promise<Record<string, SignedUpload>>
  listParts(id: string): Promise<UploadSession>
  completeUpload(id: string, data: CompleteUploadRequest): Promise<FileItem>
  cancelUpload(id: string): Promise<unknown>
  listFiles(params: Record<string, unknown>): Promise<FilePage>
  download(id: string, inline?: boolean): Promise<SignedUpload>
  rename(id: string, name: string): Promise<FileItem>
  deleteFile(id: string): Promise<unknown>
}

const SHA256_K = [
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
] as const

const rotate = (value: number, count: number) => (value >>> count) | (value << (32 - count))

/** 分块 SHA-256，避免大文件一次性读入内存。 */
export async function sha256File(file: Blob, onProgress?: (value: number) => void, signal?: AbortSignal): Promise<string> {
  const state = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]
  const words = new Uint32Array(64)
  const block = new Uint8Array(64)
  const view = new DataView(block.buffer)
  let buffered = 0
  let total = 0

  const compress = () => {
    for (let index = 0; index < 16; index++) words[index] = view.getUint32(index * 4)
    for (let index = 16; index < 64; index++) {
      const x = words[index - 15]!
      const y = words[index - 2]!
      const s0 = rotate(x, 7) ^ rotate(x, 18) ^ (x >>> 3)
      const s1 = rotate(y, 17) ^ rotate(y, 19) ^ (y >>> 10)
      words[index] = (words[index - 16]! + s0 + words[index - 7]! + s1) >>> 0
    }
    let [a, b, c, d, e, f, g, h] = state as [
      number, number, number, number, number, number, number, number,
    ]
    for (let index = 0; index < 64; index++) {
      const s1 = rotate(e, 6) ^ rotate(e, 11) ^ rotate(e, 25)
      const choice = (e & f) ^ (~e & g)
      const temp1 = (h + s1 + choice + SHA256_K[index]! + words[index]!) >>> 0
      const s0 = rotate(a, 2) ^ rotate(a, 13) ^ rotate(a, 22)
      const majority = (a & b) ^ (a & c) ^ (b & c)
      const temp2 = (s0 + majority) >>> 0
      h = g; g = f; f = e; e = (d + temp1) >>> 0
      d = c; c = b; b = a; a = (temp1 + temp2) >>> 0
    }
    state[0] = (state[0]! + a) >>> 0; state[1] = (state[1]! + b) >>> 0
    state[2] = (state[2]! + c) >>> 0; state[3] = (state[3]! + d) >>> 0
    state[4] = (state[4]! + e) >>> 0; state[5] = (state[5]! + f) >>> 0
    state[6] = (state[6]! + g) >>> 0; state[7] = (state[7]! + h) >>> 0
  }

  const update = (chunk: Uint8Array) => {
    let offset = 0
    total += chunk.length
    if (buffered) {
      const count = Math.min(64 - buffered, chunk.length)
      block.set(chunk.subarray(0, count), buffered)
      buffered += count; offset += count
      if (buffered === 64) { compress(); buffered = 0 }
    }
    while (offset + 64 <= chunk.length) {
      block.set(chunk.subarray(offset, offset + 64))
      compress(); offset += 64
    }
    block.set(chunk.subarray(offset), buffered)
    buffered += chunk.length - offset
  }

  const reader = file.stream().getReader()
  while (true) {
    signal?.throwIfAborted()
    const { done, value } = await reader.read()
    if (done) break
    update(value)
    onProgress?.(total)
  }
  const bitLength = total * 8
  block[buffered++] = 0x80
  if (buffered > 56) { block.fill(0, buffered); compress(); buffered = 0 }
  block.fill(0, buffered, 56)
  view.setUint32(56, Math.floor(bitLength / 0x100000000))
  view.setUint32(60, bitLength >>> 0)
  compress()
  return state.map((value) => value.toString(16).padStart(8, '0')).join('')
}

function put(upload: SignedUpload, body: Blob, onProgress?: (loaded: number) => void, signal?: AbortSignal): Promise<string> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(new Error('上传已取消'))
      return
    }
    const xhr = new XMLHttpRequest()
    const abort = () => xhr.abort()
    const cleanup = () => signal?.removeEventListener('abort', abort)
    signal?.addEventListener('abort', abort, { once: true })
    xhr.open(upload.method, upload.url)
    for (const [name, value] of Object.entries(upload.headers)) xhr.setRequestHeader(name, value)
    xhr.timeout = 120_000
    xhr.upload.onprogress = (event) => onProgress?.(event.loaded)
    xhr.onerror = () => {
      cleanup()
      reject(new Error('网络连接失败，请检查云存储跨域配置后重试'))
    }
    xhr.ontimeout = () => { cleanup(); reject(new Error('上传超时，请重试')) }
    xhr.onabort = () => { cleanup(); reject(new Error('上传已取消')) }
    xhr.onload = () => {
      cleanup()
      if (xhr.status >= 200 && xhr.status < 300) resolve(xhr.getResponseHeader('ETag') || '')
      else reject(new Error(`云存储拒绝上传（HTTP ${xhr.status}）`))
    }
    xhr.send(body)
  })
}

async function putWithRetry(
  upload: SignedUpload,
  body: Blob,
  onProgress?: (loaded: number) => void,
  signal?: AbortSignal,
  refresh?: () => Promise<SignedUpload>,
): Promise<string> {
  let lastError: unknown
  let current = upload
  for (let attempt = 0; attempt < 3; attempt++) {
    signal?.throwIfAborted()
    try { return await put(current, body, onProgress, signal) }
    catch (error) {
      lastError = error
      if (signal?.aborted) throw error
      if (attempt < 2) {
        await new Promise((resolve) => setTimeout(resolve, 1000 * 2 ** attempt))
        if (refresh) current = await refresh()
      }
    }
  }
  throw lastError
}

async function runParts<T>(items: T[], limit: number, worker: (item: T) => Promise<void>): Promise<void> {
  let cursor = 0
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (cursor < items.length) {
      const item = items[cursor++]!
      await worker(item)
    }
  }))
}

export interface UploadOptions {
  onProgress?: (percent: number) => void
  signal?: AbortSignal
  onSession?: (session: CreateUploadResponse) => void
}

async function uploadSession(api: FileStorageApi, session: CreateUploadResponse | UploadSession, file: Blob, options: UploadOptions = {}): Promise<FileItem> {
  const loadedByPart = new Map<number, number>()
  const initialParts = 'uploadedParts' in session ? session.uploadedParts : []
  const uploaded = new Map(initialParts.map((part) => [part.partNumber, part.etag]))
  let persistedBytes = initialParts.reduce((sum, part) => sum + part.size, 0)
  const report = () => {
    const active = [...loadedByPart.values()].reduce((sum, value) => sum + value, 0)
    const loaded = Math.min(file.size, persistedBytes + active)
    options.onProgress?.(Math.min(99, 10 + Math.round(loaded / file.size * 89)))
  }
  const uploadPart = async (partNumber: number, signed?: SignedUpload) => {
    options.signal?.throwIfAborted()
    const start = (partNumber - 1) * session.partSize
    const body = file.slice(start, Math.min(start + session.partSize, file.size), session.mode === 'multipart' ? 'application/octet-stream' : file.type)
    const initial = signed || (await signBatch(api, session.file.id, [partNumber]))[String(partNumber)]
    if (!initial) throw new Error(`分片 ${partNumber} 签名地址缺失`)
    const refresh = session.mode === 'single'
      ? async () => {
          const latest = await api.listParts(session.file.id)
          if (!latest.upload) throw new Error('单文件上传地址已过期，请重新续传')
          return latest.upload
        }
      : async () => (await signBatch(api, session.file.id, [partNumber]))[String(partNumber)]
    const etag = await putWithRetry(initial, body, (loaded) => {
      loadedByPart.set(partNumber, loaded); report()
    }, options.signal, async () => {
      const latest = await refresh()
      if (!latest) throw new Error(`分片 ${partNumber} 签名地址缺失`)
      return latest
    })
    uploaded.set(partNumber, etag.trim().replace(/^"|"$/g, ''))
    loadedByPart.delete(partNumber)
    persistedBytes += body.size
    report()
  }

  if (session.mode === 'single') {
    const signed = 'upload' in session ? session.upload : undefined
    if (!signed) throw new Error('单文件上传地址已过期，请重新续传')
    await uploadPart(1, signed)
    const etag = uploaded.get(1)
    if (!etag) throw new Error('未读取到 ETag，请在云存储跨域规则中暴露 ETag 响应头')
    const completed = await api.completeUpload(session.file.id, { etag, parts: [] })
    options.onProgress?.(100)
    return completed
  }

  const missing = Array.from({ length: session.totalParts }, (_, index) => index + 1).filter((part) => !uploaded.has(part))
  for (let index = 0; index < missing.length; index += 30) {
    const batch = missing.slice(index, index + 30)
    const signed = await signBatch(api, session.file.id, batch)
    await runParts(batch, 3, (part) => uploadPart(part, signed[String(part)]))
  }
  const parts = [...uploaded.entries()].sort(([a], [b]) => a - b).map(([partNumber, etag]) => ({ partNumber, etag }))
  const completed = await api.completeUpload(session.file.id, { parts })
  options.onProgress?.(100)
  return completed
}

async function signBatch(api: FileStorageApi, id: string, partNumbers: number[]): Promise<Record<string, SignedUpload>> {
  const signed: Record<string, SignedUpload> = {}
  for (let index = 0; index < partNumbers.length; index += 100) {
    Object.assign(signed, await api.signParts(id, partNumbers.slice(index, index + 100)))
  }
  return signed
}

export async function uploadFile(api: FileStorageApi, file: File, options: UploadOptions = {}): Promise<FileItem> {
  options.signal?.throwIfAborted()
  options.onProgress?.(0)
  const sha256 = await sha256File(file, (loaded) => options.onProgress?.(Math.round(loaded / file.size * 10)), options.signal)
  options.signal?.throwIfAborted()
  const session = await api.createUpload({ name: file.name, size: file.size, mime: file.type || 'application/octet-stream', sha256 })
  options.onSession?.(session)
  if (options.signal?.aborted) {
    await api.cancelUpload(session.file.id).catch(() => undefined)
    options.signal.throwIfAborted()
  }
  return uploadSession(api, session, file, options)
}

export async function resumeUpload(api: FileStorageApi, fileId: string, file: File, options: UploadOptions = {}): Promise<FileItem> {
  const session = await api.listParts(fileId)
  if (session.file.size !== file.size) throw new Error('文件大小与会话不一致，无法续传')
  const sha256 = await sha256File(file, (loaded) => options.onProgress?.(Math.round(loaded / file.size * 10)), options.signal)
  options.signal?.throwIfAborted()
  if (sha256.toLowerCase() !== session.file.sha256.toLowerCase()) throw new Error('文件内容与会话不一致，无法续传')
  return uploadSession(api, session, file, options)
}

export function formatFileSize(size: number): string {
  if (size < 1024) return `${size} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = size / 1024
  let index = 0
  while (value >= 1024 && index < units.length - 1) { value /= 1024; index++ }
  return `${value.toFixed(index === 0 ? 0 : 2)} ${units[index]}`
}
