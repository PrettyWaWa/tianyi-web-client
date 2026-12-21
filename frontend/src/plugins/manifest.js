// 插件清单校验与版本比较（商店索引解析与本地安装共用，无副作用）
//
// 商店索引 schema（plugin-store/store.json）：
//   { schema: 1, name, updated, plugins: [ { id, name, version, description, author,
//     homepage?, tags?, icon?, entry, sha256? } ] }
// entry 必须是商店目录内的相对路径（如 plugins/copy-name/plugin.js），解析后仍须与 store.json 同源同目录。

const ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const VERSION_RE = /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/
const ENTRY_RE = /^[A-Za-z0-9._/-]+$/

function text(value, max) {
  return typeof value === 'string' ? value.trim().slice(0, max) : ''
}

export function normalizeIcon(icon) {
  const list = Array.isArray(icon) ? icon : (typeof icon === 'string' ? [icon] : [])
  return list
    .filter((d) => typeof d === 'string' && d.trim())
    .map((d) => d.trim().slice(0, 400))
    .slice(0, 8)
}

export function resolveEntryUrl(entry, storeUrl, id = '') {
  const tag = id ? `插件 ${id} ` : ''
  if (typeof entry !== 'string' || !entry) throw new Error(`${tag}缺少入口文件 entry`)
  if (
    /^[a-z][a-z0-9+.-]*:/i.test(entry) ||
    entry.startsWith('//') ||
    entry.startsWith('/') ||
    entry.startsWith('\\') ||
    entry.includes('\\') ||
    entry.includes('..') ||
    !ENTRY_RE.test(entry)
  ) {
    throw new Error(`${tag}的入口路径必须是商店目录内的相对路径`)
  }
  let base
  try {
    base = new URL(storeUrl)
  } catch {
    throw new Error('商店地址无效')
  }
  if (base.protocol !== 'https:' && base.protocol !== 'http:') {
    throw new Error('商店地址必须以 http:// 或 https:// 开头')
  }
  const resolved = new URL(entry, base)
  const baseDir = new URL('.', base)
  if (resolved.origin !== baseDir.origin || !resolved.href.startsWith(baseDir.href)) {
    throw new Error(`${tag}的入口路径越出了商店目录`)
  }
  return resolved.href
}

/**
 * 校验并规范化插件清单元数据。
 * @param {object} raw 商店索引条目或已保存的清单
 * @param {{ storeUrl?: string }} [opts] 传入 storeUrl 时同时解析 entry → entryUrl
 */
export function normalizeManifest(raw, { storeUrl } = {}) {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) throw new Error('插件条目格式无效')
  const id = typeof raw.id === 'string' ? raw.id.trim() : ''
  if (!ID_RE.test(id)) throw new Error('插件 id 需为 2–40 位小写字母、数字或连字符，且以字母开头')
  const name = text(raw.name, 40)
  if (!name) throw new Error(`插件 ${id} 缺少名称`)
  const version = typeof raw.version === 'string' ? raw.version.trim() : ''
  if (!VERSION_RE.test(version)) throw new Error(`插件 ${id} 的版本号无效（示例：1.0.0）`)

  let homepage = ''
  if (raw.homepage != null && raw.homepage !== '') {
    try {
      const u = new URL(String(raw.homepage))
      if (u.protocol !== 'https:' && u.protocol !== 'http:') throw new Error('protocol')
      homepage = u.href.slice(0, 300)
    } catch {
      throw new Error(`插件 ${id} 的主页地址无效（需为 http/https URL）`)
    }
  }

  const tags = Array.isArray(raw.tags)
    ? raw.tags
        .filter((t) => typeof t === 'string' && t.trim())
        .map((t) => t.trim().slice(0, 16))
        .slice(0, 6)
    : []

  let sha256 = ''
  if (raw.sha256 != null && raw.sha256 !== '') {
    const s = String(raw.sha256).trim().toLowerCase()
    if (!/^[0-9a-f]{64}$/.test(s)) throw new Error(`插件 ${id} 的 sha256 格式无效（需为 64 位十六进制）`)
    sha256 = s
  }

  const out = {
    id,
    name,
    version,
    description: text(raw.description, 300),
    author: text(raw.author, 60),
    homepage,
    tags,
    icon: normalizeIcon(raw.icon),
    ...(sha256 ? { sha256 } : {})
  }
  if (storeUrl) {
    out.entry = typeof raw.entry === 'string' ? raw.entry.trim() : ''
    out.entryUrl = resolveEntryUrl(out.entry, storeUrl, id)
  } else if (typeof raw.entry === 'string' && raw.entry.trim()) {
    out.entry = raw.entry.trim()
  }
  return out
}

/** 解析商店索引 JSON；单个条目无效时跳过，不影响其他插件 */
export function parseStoreIndex(data, storeUrl) {
  if (!data || typeof data !== 'object' || !Array.isArray(data.plugins)) {
    throw new Error('商店索引缺少 plugins 数组')
  }
  if (data.schema != null && data.schema !== 1) {
    throw new Error(`不支持的商店索引版本：${data.schema}`)
  }
  const seen = new Set()
  const items = []
  for (const raw of data.plugins) {
    try {
      const manifest = normalizeManifest(raw, { storeUrl })
      if (seen.has(manifest.id)) continue
      seen.add(manifest.id)
      items.push({ ...manifest, _storeUrl: storeUrl })
    } catch (e) {
      console.warn('[plugin-store] 跳过无效条目：', e?.message || e)
    }
  }
  return items
}

/** 语义化版本比较：返回 -1 / 0 / 1（忽略预发布后缀的差异，只比较前三段数字） */
export function compareVersions(a, b) {
  const parse = (v) => String(v || '').split(/[-+]/)[0].split('.').map((n) => parseInt(n, 10) || 0)
  const x = parse(a)
  const y = parse(b)
  const len = Math.max(x.length, y.length, 3)
  for (let i = 0; i < len; i += 1) {
    const d = (x[i] || 0) - (y[i] || 0)
    if (d) return d > 0 ? 1 : -1
  }
  return 0
}
