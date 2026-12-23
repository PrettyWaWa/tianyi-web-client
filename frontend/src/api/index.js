const BASE = import.meta.env.VITE_API_BASE || ''

export class ApiError extends Error {
  constructor(code, message, status) {
    super(message)
    this.name = 'ApiError'
    this.code = code
    this.status = status
  }
}

async function req(path, opts = {}) {
  const res = await fetch(BASE + path, {
    headers: { 'Content-Type': 'application/json' },
    ...opts
  })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    const err = body?.error
    if (err && typeof err === 'object') {
      throw new ApiError(err.code || `HTTP_${res.status}`, err.message || `请求失败 ${res.status}`, res.status)
    }
    throw new ApiError(`HTTP_${res.status}`, typeof err === 'string' && err ? err : `请求失败 ${res.status}`, res.status)
  }
  return res.json()
}

export const api = {
  authStatus: () => req('/api/auth/status'),
  qrGenerate: () => req('/api/auth/qr/generate', { method: 'POST' }),
  qrPoll: (loginId) => req(`/api/auth/qr/poll/${encodeURIComponent(loginId)}`),
  // 第一步：账号密码初始化登录
  passwordLogin: (username, password) => req('/api/auth/password', {
    method: 'POST',
    body: JSON.stringify({ username, password })
  }),
  // 第二步：提交图形验证码（绑定 login_id）
  submitCaptcha: (loginId, validateCode) => req('/api/auth/password/captcha', {
    method: 'POST',
    body: JSON.stringify({ login_id: loginId, validate_code: validateCode })
  }),
  // 第二步：提交短信二次校验码（绑定 login_id）
  smsSubmit: (loginId, code) => req('/api/auth/sms', {
    method: 'POST',
    body: JSON.stringify({ login_id: loginId, code })
  }),
  logout: () => req('/api/auth/logout', { method: 'POST' }),
  // 文件列表：scope='personal'|'family'；personal 根目录 parent_id 为 '-11'，family 根目录为空串（必须编码进 URL）
  listFiles: (parentId, scope = 'personal') =>
    req(`/api/files?scope=${encodeURIComponent(scope)}&parent_id=${encodeURIComponent(parentId ?? '')}`),
  // 下载直链：GET /api/files/download/{scope}/{id}；opts 透传 fetch 参数（如 { signal } 用于超时/中止）
  downloadUrl: (id, scope = 'personal', opts = {}) =>
    req(`/api/files/download/${encodeURIComponent(scope)}/${encodeURIComponent(id)}`, opts),
  // 新建文件夹
  mkdir: (scope, parentId, name) => req('/api/files/mkdir', {
    method: 'POST',
    body: JSON.stringify({ scope, parent_id: parentId, name })
  }),
  // 重命名文件/文件夹
  rename: (scope, id, isDir, name) => req('/api/files/rename', {
    method: 'POST',
    body: JSON.stringify({ scope, id, is_dir: !!isDir, name })
  }),
  // 删除（移入回收站）；items: [{ id, name, is_dir }]
  deleteFiles: (scope, items) => req('/api/files/delete', {
    method: 'POST',
    body: JSON.stringify({ scope, items })
  }),
  // 移动/复制到目标目录；action: 'move' | 'copy'
  transfer: (scope, action, items, targetId, targetName) => req('/api/files/transfer', {
    method: 'POST',
    body: JSON.stringify({
      scope,
      action,
      items,
      target_id: targetId,
      target_name: targetName || ''
    })
  }),
  // 云盘容量：{ total, used, free, updated_at }（单位字节；未登录返回 401 JSON error）
  capacity: () => req('/api/capacity'),
  // 音乐曲库（只读）：{ enabled, status, error, scanned_at, scope, counts, artists, albums, tracks }
  musicLibrary: () => req('/api/music/library'),
  // 音乐服务器（Emby 兼容接口）管理：settings 读写 / 触发扫描 / 状态轮询
  musicSettings: () => req('/api/music/settings'),
  // password 传空串表示保持不变；保存后返回与 GET 相同结构
  saveMusicSettings: (payload) => req('/api/music/settings', {
    method: 'PUT',
    body: JSON.stringify(payload)
  }),
  musicRescan: () => req('/api/music/rescan', { method: 'POST' }),
  musicStatus: () => req('/api/music/status'),
  // 创建上传会话（M2）：返回
  // { status: 'uploading' | 'done', session_id?, upload_file_id?, slice_size, slice_count, expires_in?, file? }
  // status='done' 表示秒传命中、文件已创建；文件超过单个分片时需传 sliceMd5（各分片 MD5 以 \n 连接的 MD5）
  createUploadSession: ({ scope = 'personal', parentId, fileName, fileSize, md5, sliceMd5 = '', overwrite = false }) =>
    req('/api/upload/session', {
      method: 'POST',
      body: JSON.stringify({
        scope,
        parent_id: parentId,
        file_name: fileName,
        file_size: fileSize,
        md5,
        slice_md5: sliceMd5,
        overwrite
      })
    }),
  // 申请分片上传地址：parts: [{ part_number, md5_base64 }]（md5_base64 为分片原始字节 MD5 的 Base64）
  // 返回 { parts: [{ part_number, url, headers }] }，按分片号升序；url 为上游预签名直传地址，
  // headers 需原样携带（其中 Date 为浏览器禁止设置的头，直传失败时由 uploadPartProxy 兜底）
  uploadPartUrls: (sessionId, parts) =>
    req(`/api/upload/session/${encodeURIComponent(sessionId)}/part-urls`, {
      method: 'POST',
      body: JSON.stringify({ parts })
    }),
  // 后端中转上传单个分片（直传兜底）：blob 为分片原始字节；md5Base64 与申请地址时一致。
  // 用 XHR 以便拿到真实上传进度（fetch 上传不支持 progress）；signal 可中止。
  uploadPartProxy: (sessionId, partNumber, md5Base64, blob, { signal, onProgress } = {}) => {
    const url = `${BASE}/api/upload/session/${encodeURIComponent(sessionId)}/part/${partNumber}?md5=${encodeURIComponent(md5Base64)}`
    return new Promise((resolve, reject) => {
      const abortErr = () => new DOMException('上传已取消', 'AbortError')
      if (signal?.aborted) { reject(abortErr()); return }
      const xhr = new XMLHttpRequest()
      xhr.open('PUT', url)
      xhr.setRequestHeader('Content-Type', 'application/octet-stream')
      xhr.responseType = 'text'
      const onAbort = () => xhr.abort()
      signal?.addEventListener('abort', onAbort, { once: true })
      const cleanup = () => signal?.removeEventListener('abort', onAbort)
      if (typeof onProgress === 'function') {
        xhr.upload.onprogress = (e) => {
          if (e.lengthComputable && e.total > 0) onProgress(e.loaded / e.total)
        }
      }
      xhr.onload = () => {
        cleanup()
        let body = {}
        try { body = JSON.parse(xhr.responseText || '{}') } catch { /* 非 JSON 响应按状态码处理 */ }
        if (xhr.status >= 200 && xhr.status < 300) {
          resolve(body)
        } else {
          const err = body?.error
          reject(new ApiError(err?.code || `HTTP_${xhr.status}`, err?.message || `请求失败 ${xhr.status}`, xhr.status))
        }
      }
      xhr.onerror = () => {
        cleanup()
        reject(new ApiError('NETWORK_ERROR', '网络异常，请检查连接后重试', 0))
      }
      xhr.onabort = () => {
        cleanup()
        reject(abortErr())
      }
      xhr.send(blob)
    })
  },
  // 提交上传：分片全部上传完成后调用；成功后会话立即失效，返回新文件条目（FileEntry）
  commitUploadSession: (sessionId) =>
    req(`/api/upload/session/${encodeURIComponent(sessionId)}/commit`, { method: 'POST' })
}
