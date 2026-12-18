export type StorageProviderKind = 'minio' | 'oss' | 'cos'

export interface SignedUpload {
  url: string
  method: string
  headers: Record<string, string>
  expiresAt: string
}

export interface FileItem {
  id: string
  uploaderId: string
  name: string
  mime: string
  size: number
  sha256: string
  etag: string
  provider: string
  bucket: string
  status: 'uploading' | 'completed' | 'failed' | 'deleted'
  createdAt: string
  completedAt?: string | null
}

export interface CreateUploadRequest {
  name: string
  size: number
  mime: string
  sha256: string
}

export interface CreateUploadResponse {
  file: FileItem
  mode: 'single' | 'multipart'
  partSize: number
  totalParts: number
  upload: SignedUpload
  expiresAt: string
}

export interface UploadedPart {
  partNumber: number
  etag: string
  size: number
}

export interface UploadSession {
  id: string
  file: FileItem
  mode: 'single' | 'multipart'
  partSize: number
  totalParts: number
  uploadedParts: UploadedPart[]
  upload?: SignedUpload
  expiresAt: string
}

export interface CompleteUploadRequest {
  parts: { partNumber: number; etag: string }[]
  etag?: string
}

export interface FilePage {
  items: FileItem[]
  total: number
}

export interface StorageConfig {
  enabled: boolean
  provider: StorageProviderKind
  maxFileSize: number
  multipartThreshold: number
  partSize: number
  providers: {
    minio: {
      endpoint: string
      bucket: string
      region: string
      pathStyle: boolean
      accessKey: string | SecretValue
      secretKey: string | SecretValue
    }
    oss: {
      endpoint: string
      bucket: string
      region: string
      accessKeyId: string | SecretValue
      accessKeySecret: string | SecretValue
    }
    cos: {
      endpoint: string
      bucket: string
      region: string
      secretId: string | SecretValue
      secretKey: string | SecretValue
    }
  }
}

export interface SecretValue {
  configured?: boolean
  masked?: string
}
