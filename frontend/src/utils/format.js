// 通用格式化工具：容量、百分比、时间。无副作用、无依赖。

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB']

/**
 * 字节格式化（1024 进制，1 位小数，数值与单位间保留空格）。
 * 非法输入（null / undefined / NaN / 负数）统一返回 '—'。
 * @param {unknown} value
 * @returns {string}
 */
export function formatBytes(value) {
  const num = typeof value === 'number'
    ? value
    : (typeof value === 'string' && value.trim() !== '' ? Number(value) : NaN)
  if (!Number.isFinite(num) || num < 0) return '—'
  if (num < 1024) {
    const rounded = Math.round(num)
    return rounded >= 1024 ? '1.0 KB' : `${rounded} B`
  }
  let v = num
  let i = 0
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024
    i += 1
  }
  return `${v.toFixed(1)} ${UNITS[i]}`
}

/**
 * 已用占比（0-100 整数）。total <= 0 或非法时返回 null（表示未知，UI 显示「—」）。
 * @param {unknown} total
 * @param {unknown} used
 * @returns {number|null}
 */
export function usedPercent(total, used) {
  const t = Number(total)
  if (!Number.isFinite(t) || t <= 0) return null
  const u = Number(used)
  const safeUsed = Number.isFinite(u) && u > 0 ? u : 0
  const p = (safeUsed / t) * 100
  return Math.max(0, Math.min(100, Math.round(p)))
}

/**
 * 占比对应的状态级别：<70 ok，70-89 warn，>=90 danger。
 * pct 为 null/非法时返回 'ok'（不渲染进度条，颜色无意义）。
 * @param {number|null} pct
 * @returns {'ok'|'warn'|'danger'}
 */
export function usageLevel(pct) {
  const n = Number(pct)
  if (pct === null || pct === undefined || !Number.isFinite(n)) return 'ok'
  if (n >= 90) return 'danger'
  if (n >= 70) return 'warn'
  return 'ok'
}

function pad(n) {
  return n < 10 ? `0${n}` : String(n)
}

/**
 * 容量播报句（环形 aria-label 与 progressbar aria-valuetext 共用同一句）。
 * 未知时返回「容量未知」（带域标签时为「个人云容量未知」），绝不出现 0%。
 * @param {number|null} pct
 * @param {unknown} used
 * @param {unknown} total
 * @param {string} [label] 容量域名称（未融合账户的「个人云」/「家庭云」）；合计池留空
 * @returns {string}
 */
export function usageSentence(pct, used, total, label = '') {
  const prefix = label ? `${label}，` : ''
  if (pct === null || pct === undefined || !Number.isFinite(Number(pct))) {
    return label ? `${label}容量未知` : '容量未知'
  }
  return `${prefix}存储 ${Math.round(Number(pct))}%，已用 ${formatBytes(used)}，共 ${formatBytes(total)}`
}

/**
 * 容量域（个人云 / 家庭云 …）明细行文案：「已用 465.3 GB / 共 4.0 TB」。
 * 域缺失或 total 非法时返回 '—'。
 * @param {null|undefined|{total?:unknown,used?:unknown}} bucket
 * @returns {string}
 */
export function bucketUsage(bucket) {
  if (!bucket || typeof bucket !== 'object') return '—'
  const t = Number(bucket.total)
  if (!Number.isFinite(t) || t <= 0) return '—'
  return `已用 ${formatBytes(bucket.used)} / 共 ${formatBytes(t)}`
}

/**
 * 时间格式化：YYYY-MM-DD HH:mm。无法解析时原样返回字符串，空值返回 '—'。
 * 兼容后端 "YYYY-MM-DD HH:MM:SS"（本地时间，无时区）与 ISO 串两种形式。
 * @param {unknown} value
 * @returns {string}
 */
export function formatDateTime(value) {
  if (value === null || value === undefined || value === '') return '—'
  if (typeof value === 'string') {
    // 先处理 "YYYY-MM-DD HH:MM(:SS)" 这类无时区串，避免各浏览器解析差异
    const m = value.match(/^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})/)
    if (m) return `${m[1]}-${m[2]}-${m[3]} ${m[4]}:${m[5]}`
  }
  const d = new Date(value)
  if (Number.isNaN(d.getTime())) return String(value)
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}
