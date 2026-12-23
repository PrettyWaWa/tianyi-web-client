// 插件商店客户端
//
// 商店索引托管在 GitHub 仓库（默认本仓库 plugin-store/store.json）：
// 依次尝试 jsDelivr 镜像、raw.githubusercontent.com 与本机内置镜像（构建时拷入前端的
// /plugin-store/store.json，同源加载，不依赖外网），任一可用即可；也可在插件中心
// 「商店源」填写自定义地址（本地调试可用 http://127.0.0.1:8091/store.json）。
// 商店只提供索引与入口脚本，安装后代码缓存在本机，离线也能启动。
import { reactive } from 'vue'
import { toast as pushToast } from '../store/toast'
import { compareVersions, parseStoreIndex } from './manifest'
import { installRemotePlugin, plugins, uninstallPlugin } from './registry'

export const DEFAULT_STORE_SOURCES = Object.freeze([
  'https://cdn.jsdelivr.net/gh/PrettyWaWa/tianyi-web-client@main/plugin-store/store.json',
  'https://raw.githubusercontent.com/PrettyWaWa/tianyi-web-client/main/plugin-store/store.json'
])
export const STORE_REPO_URL = 'https://github.com/PrettyWaWa/tianyi-web-client/tree/main/plugin-store'

/** 本机内置镜像源（前端构建时把仓库 plugin-store/ 拷入 dist/plugin-store/，由后端静态服务） */
export function builtinLocalStoreSource() {
  if (typeof location === 'undefined' || !location.origin) return ''
  return `${location.origin}/plugin-store/store.json`
}

/** 默认源：GitHub 两个镜像优先（内容最新），本机内置镜像兜底（不依赖外网） */
export function builtinStoreSources() {
  const local = builtinLocalStoreSource()
  return local ? [...DEFAULT_STORE_SOURCES, local] : [...DEFAULT_STORE_SOURCES]
}

const SOURCE_KEY = 'ty.pluginStore.source.v1'
const FETCH_TIMEOUT_MS = 10000
const CODE_TIMEOUT_MS = 20000

function readCustomSource() {
  try {
    return localStorage.getItem(SOURCE_KEY) || ''
  } catch {
    return ''
  }
}

function persistCustomSource(url) {
  try {
    if (url) localStorage.setItem(SOURCE_KEY, url)
    else localStorage.removeItem(SOURCE_KEY)
  } catch {
    /* ignore */
  }
}

export const storeState = reactive({
  loading: false,
  loaded: false,
  error: '',
  sourceUsed: '',
  items: [],
  busy: {},
  errors: {},
  customSource: readCustomSource()
})

let loadSeq = 0

export function storeSources() {
  return storeState.customSource ? [storeState.customSource] : builtinStoreSources()
}

export function hostOf(url) {
  try {
    return new URL(url).host
  } catch {
    return String(url || '')
  }
}

async function fetchText(url, timeoutMs) {
  const ctrl = new AbortController()
  const timer = setTimeout(() => ctrl.abort(), timeoutMs)
  try {
    const res = await fetch(url, { signal: ctrl.signal, cache: 'no-store' })
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    return await res.text()
  } catch (e) {
    if (e?.name === 'AbortError') throw new Error('请求超时')
    throw new Error(e?.message || '网络错误')
  } finally {
    clearTimeout(timer)
  }
}

/** 拉取商店索引；force=true 忽略已加载状态重新请求（保留旧列表直到新结果返回或报错） */
export async function loadStore({ force = false } = {}) {
  if (!force && (storeState.loading || storeState.loaded)) return
  const seq = ++loadSeq
  storeState.loading = true
  storeState.error = ''
  const sources = storeSources()
  let lastErr = ''
  for (const url of sources) {
    try {
      const text = await fetchText(url, FETCH_TIMEOUT_MS)
      let data
      try {
        data = JSON.parse(text)
      } catch {
        throw new Error('索引不是合法 JSON')
      }
      const items = parseStoreIndex(data, url)
      if (seq !== loadSeq) return
      storeState.items = items
      storeState.loaded = true
      storeState.sourceUsed = url
      storeState.error = ''
      storeState.errors = {}
      storeState.loading = false
      return
    } catch (e) {
      lastErr = `${hostOf(url)}（${e?.message || '加载失败'}）`
    }
  }
  if (seq !== loadSeq) return
  storeState.loading = false
  storeState.error = `无法加载插件商店：${lastErr || '网络不可用'}`
}

/** 商店条目相对本机已安装插件的状态：'install' | 'update' | 'installed' | 'reinstall' */
export function storeStatusOf(item) {
  const inst = plugins.find((p) => p.id === item.id)
  if (!inst) return 'install'
  if (inst.status === 'error') return 'reinstall'
  if (compareVersions(item.version, inst.version) > 0) return 'update'
  return 'installed'
}

/** 从商店安装 / 更新插件（busy 与错误按插件 id 记录，供卡片展示） */
export async function installFromStore(item) {
  if (!item || !item.id || storeState.busy[item.id]) return
  const installed = plugins.some((p) => p.id === item.id)
  const mode = installed ? 'updating' : 'installing'
  storeState.busy[item.id] = mode
  storeState.errors[item.id] = ''
  try {
    const code = await fetchText(item.entryUrl, CODE_TIMEOUT_MS)
    const manifest = {
      id: item.id,
      name: item.name,
      version: item.version,
      description: item.description,
      author: item.author,
      homepage: item.homepage,
      tags: item.tags,
      icon: item.icon,
      entry: item.entry,
      sha256: item.sha256
    }
    const rec = await installRemotePlugin({
      manifest,
      code,
      sourceUrl: item._storeUrl || storeState.sourceUsed || ''
    })
    if (rec && rec.status === 'error') {
      pushToast(`已安装 ${item.name}，但启用失败：${rec.error}`, 'warn')
    } else {
      pushToast(
        mode === 'updating' ? `已更新 ${item.name} 至 v${item.version}` : `已安装 ${item.name}`,
        'ok'
      )
    }
  } catch (e) {
    storeState.errors[item.id] = e?.message || '安装失败'
  } finally {
    delete storeState.busy[item.id]
  }
}

/** 卸载插件（内置插件会失败并以 toast 提示） */
export function uninstallById(id) {
  try {
    const ok = uninstallPlugin(id)
    if (ok) {
      delete storeState.errors[id]
      delete storeState.busy[id]
    }
    return ok
  } catch (e) {
    pushToast(e?.message || '卸载失败', 'danger')
    return false
  }
}

function resetLoaded() {
  storeState.items = []
  storeState.loaded = false
  storeState.sourceUsed = ''
  storeState.error = ''
  storeState.errors = {}
}

/** 设置自定义商店索引地址；空串表示恢复默认 GitHub 源 */
export function setStoreSource(raw) {
  const value = String(raw || '').trim()
  if (value) {
    let u
    try {
      u = new URL(value)
    } catch {
      throw new Error('请输入完整的商店索引地址（以 http:// 或 https:// 开头）')
    }
    if (u.protocol !== 'https:' && u.protocol !== 'http:') {
      throw new Error('商店地址必须以 http:// 或 https:// 开头')
    }
  }
  persistCustomSource(value)
  storeState.customSource = value
  resetLoaded()
  return loadStore({ force: true })
}

export function resetStoreSource() {
  persistCustomSource('')
  storeState.customSource = ''
  resetLoaded()
  return loadStore({ force: true })
}
