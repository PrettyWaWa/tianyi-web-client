// 分片上传通道 + 前端分片/MD5 规则。
//
// 分片上传通道：浏览器直传上游预签名地址优先，失败自动回退后端中转兜底。
// 上游分片地址的必需请求头里包含 `Date`，而 `Date` 是浏览器禁止脚本设置的请求头
// （Fetch 规范 forbidden request header），浏览器会静默丢弃它，导致上游返回
// 400/403 AccessDenied。因此直传通常会被拒绝，实际由后端中转完成；保留直传尝试
// 以便上游策略变化或个别存储域允许时自动走直连、少占后端带宽。
import { api } from '../api/index.js'
import { Md5, bytesToBase64 } from './md5.js'

export const UPLOAD_MIB = 1024 * 1024

/**
 * 分片大小（与后端 driver::upload_slice_size 及 OpenList CASSliceSize 一致）：
 * 默认 10 MiB；超过 10 MiB*999 用 20 MiB；超过 10 MiB*2*999 放大到 ≥50 MiB 的 10 MiB 倍数。
 * 注意小文件同样取 10 MiB（上游要求不能等于文件大小）。
 */
export function sliceSizeForSize(fileSize) {
  const base = 10 * UPLOAD_MIB
  if (fileSize > base * 2 * 999) {
    const parts = Math.ceil((fileSize / 1999) / base)
    return Math.max(parts, 5) * base
  }
  if (fileSize > base * 999) return base * 2
  return base
}

/** 分片数（与后端 driver::upload_slice_count 一致）：不超过单片为 1 片，否则向上取整 */
export function sliceCountForSize(fileSize) {
  if (!(fileSize > 0)) return 0
  const slice = sliceSizeForSize(fileSize)
  return fileSize <= slice ? 1 : Math.ceil(fileSize / slice)
}

function abortError() {
  return new DOMException('上传已取消', 'AbortError')
}

/** 让出主线程，保证校验大文件时页面仍可交互 */
function yieldToUi() {
  return new Promise((resolve) => setTimeout(resolve, 0))
}

/**
 * 流式计算文件摘要：文件整体 MD5、分片 MD5（hex + base64）与多片时的 slice_md5。
 * 采用 4 MiB 顺序读取，避免整文件载入内存；每段读取后让出主线程并回报进度。
 * @param {Blob|File} file
 * @param {{onProgress?: (ratio: number) => void, signal?: AbortSignal, readSize?: number}} [opts]
 * @returns {Promise<{md5: string, sliceMd5: string, sliceSize: number, sliceCount: number,
 *   parts: {hex: string, base64: string}[]}>}
 *   md5 为大写 32 位 hex；parts[i] 为第 i+1 片 MD5 的 hex（大写）与原始 16 字节 Base64
 */
export async function hashFile(file, { onProgress, signal, readSize = 4 * UPLOAD_MIB } = {}) {
  const size = file.size
  const sliceSize = sliceSizeForSize(size)
  const sliceCount = sliceCountForSize(size)
  if (!sliceCount) throw new Error('文件为空，无法上传')
  const fileMd5 = new Md5()
  const parts = []
  for (let i = 0; i < sliceCount; i++) {
    if (signal?.aborted) throw abortError()
    const start = i * sliceSize
    const end = Math.min(start + sliceSize, size)
    const partMd5 = sliceCount === 1 ? fileMd5 : new Md5()
    let pos = start
    while (pos < end) {
      if (signal?.aborted) throw abortError()
      const stop = Math.min(pos + readSize, end)
      const buf = new Uint8Array(await file.slice(pos, stop).arrayBuffer())
      if (signal?.aborted) throw abortError()
      fileMd5.update(buf)
      if (partMd5 !== fileMd5) partMd5.update(buf)
      pos = stop
      onProgress?.(pos / size)
      await yieldToUi()
    }
    if (partMd5 !== fileMd5) {
      const digest = partMd5.digestBytes()
      parts.push({ hex: hexUpper(digest), base64: bytesToBase64(digest) })
    }
  }
  const fileDigest = fileMd5.digestBytes()
  const md5 = hexUpper(fileDigest)
  let partList
  if (sliceCount === 1) {
    partList = [{ hex: md5, base64: bytesToBase64(fileDigest) }]
  } else {
    partList = parts
  }
  let sliceMd5 = md5
  if (sliceCount > 1) {
    // slice_md5 = md5(各分片 MD5 大写 hex 以 \n 连接的字符串)
    const joined = partList.map((p) => p.hex).join('\n')
    sliceMd5 = new Md5().update(new TextEncoder().encode(joined)).digestHex().toUpperCase()
  }
  return { md5, sliceMd5, sliceSize, sliceCount, parts: partList }
}

function hexUpper(bytes) {
  let out = ''
  for (let i = 0; i < bytes.length; i++) out += bytes[i].toString(16).padStart(2, '0')
  return out.toUpperCase()
}

/**
 * 尝试浏览器直传分片到上游预签名地址。
 * 返回 true 表示上游返回 2xx；任何异常（CORS、被禁用请求头导致签名失败、网络错误）返回 false。
 */
async function tryDirectPut(target, chunk, signal) {
  if (!target?.url) return false
  try {
    const res = await fetch(target.url, {
      method: 'PUT',
      headers: target.headers || {},
      body: chunk,
      mode: 'cors',
      credentials: 'omit',
      cache: 'no-store',
      signal
    })
    return res.ok
  } catch {
    return false
  }
}

/**
 * 批量申请分片上传地址。
 * @param {string} sessionId
 * @param {{partNumber: number, md5Base64: string}[]} parts
 * @returns {Promise<Map<number, {url: string, headers: Record<string, string>}>>}
 */
export async function fetchPartTargets(sessionId, parts) {
  const res = await api.uploadPartUrls(
    sessionId,
    parts.map((p) => ({ part_number: p.partNumber, md5_base64: p.md5Base64 }))
  )
  const map = new Map()
  for (const t of res.parts || []) {
    map.set(t.part_number, { url: t.url, headers: t.headers || {} })
  }
  return map
}

/**
 * 上传一个分片：先尝试直传，失败（或上游未 2xx）自动改走后端中转。
 * @param {object} p
 * @param {string} p.sessionId
 * @param {number} p.partNumber
 * @param {string} p.md5Base64 分片原始字节 MD5 的 Base64
 * @param {Blob|ArrayBuffer|Uint8Array} p.chunk 分片数据
 * @param {{url: string, headers: Record<string, string>}} [p.target] fetchPartTargets 返回的直传目标
 * @param {AbortSignal} [p.signal]
 * @returns {Promise<'direct' | 'proxy'>} 实际成功使用的通道
 */
export async function putPart({ sessionId, partNumber, md5Base64, chunk, target, signal, onProgress }) {
  if (signal?.aborted) throw abortError()
  const body = chunk instanceof Blob ? chunk : new Blob([chunk], { type: 'application/octet-stream' })
  if (await tryDirectPut(target, body, signal)) {
    onProgress?.(1)
    return 'direct'
  }
  if (signal?.aborted) throw abortError()
  await api.uploadPartProxy(sessionId, partNumber, md5Base64, body, { signal, onProgress })
  return 'proxy'
}
