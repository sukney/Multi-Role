import request from '../../request'
import type { FileStorageApi } from '@shared/utils/upload'
import type {
  CompleteUploadRequest,
  CreateUploadRequest,
  CreateUploadResponse,
  FileItem,
  FilePage,
} from '@shared/types/storage'

export const testStorage = () => request.get<{ success: boolean; provider: string }>('/storage/test')

export const fileApi: FileStorageApi = {
  createUpload: (data: CreateUploadRequest) => request.post<CreateUploadResponse>('/files/uploads', data),
  signParts: async (id, partNumbers) => {
    const result = await request.post<{ parts: Record<string, import('@shared/types/storage').SignedUpload> }>(`/files/${id}/parts:sign`, { partNumbers })
    return result.parts
  },
  listParts: (id) => request.get(`/files/${id}/parts`),
  completeUpload: (id: string, data: CompleteUploadRequest) => request.post<FileItem>(`/files/${id}/complete`, data),
  cancelUpload: (id) => request.delete(`/files/${id}/upload`),
  listFiles: (params) => request.get<FilePage>('/files', { params }),
  download: (id, inline) => request.get(`/files/${id}/download`, { params: inline ? { inline: true } : undefined }),
  rename: (id, name: string) => request.put<FileItem>(`/files/${id}/name`, { name }),
  deleteFile: (id) => request.delete(`/files/${id}`),
}
