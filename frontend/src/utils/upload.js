// 分片上传通道：浏览器直传上游预签名地址优先，失败自动回退后端中转兜底。
//
// 上游分片地址的必需请求头里包含 `Date`，而 `Date` 是浏览器禁止脚本设置的请求头
// （Fetch 规范 forbidden request header），浏览器会静默丢弃它，导致上游返回
// 400/403 AccessDenied。因此直传通常会被拒绝，实际由后端中转完成；保留直传尝试
// 以便上游策略变化或个别存储域允许时自动走直连、少占后端带宽。
import { api } from '../api'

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
export async function putPart({ sessionId, partNumber, md5Base64, chunk, target, signal }) {
  const body = chunk instanceof Blob ? chunk : new Blob([chunk], { type: 'application/octet-stream' })
  if (await tryDirectPut(target, body, signal)) return 'direct'
  await api.uploadPartProxy(sessionId, partNumber, md5Base64, body)
  return 'proxy'
}
