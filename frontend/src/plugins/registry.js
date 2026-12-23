// 插件注册表（模块级单例）
//
// 设计要点：
//  - 贡献（nav / view / drawerPanel / fileAction / headerAction / settingsSection）只在 activate 成功后提交；
//    activate 抛错则整批丢弃并把插件标记为 error —— 不会产生任何「半注册」贡献。
//  - enabled 状态持久化在 localStorage['ty.plugins.v1'] = { [id]: boolean }；
//    未记录时默认关闭，只有 builtin + defaultEnabled 的核心插件默认开启（容量插件）。
//  - 停用会真正注销全部贡献（含插件自己 onDispose / activate 返回的清理函数），
//    并在当前 hash 指向该插件视图时回到 #files；其抽屉打开时一并关闭。
//  - 商店插件（remote）：清单元数据 + 入口代码（ESM，导出 activate(ctx)）保存在
//    localStorage['ty.plugins.installed.v1']；启动时由 restoreInstalledPlugins() 从本地缓存恢复
//    （Blob URL + 动态 import），因此离线可用；安装时可选做 SHA-256 完整性校验。
//  - 卸载仅适用于商店插件：销毁运行时、注销全部贡献、删除本地包与插件命名空间数据，
//    并回收 Blob URL；内置插件只能停用。
import {
  computed,
  defineComponent,
  Fragment,
  h,
  markRaw,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch
} from 'vue'
import { api } from '../api'
import { toast as pushToast } from '../store/toast'
import { capacityPlugin } from './builtin/capacity'
import { musicServerPlugin } from './builtin/music'
import { normalizeIcon, normalizeManifest } from './manifest'

const STORAGE_KEY = 'ty.plugins.v1'
const INSTALLED_KEY = 'ty.plugins.installed.v1'
const DATA_PREFIX = 'ty.plugin.data.'
const MAX_PLUGIN_BYTES = 300 * 1024

/** 全应用唯一的抽屉状态：open + panelId */
export const drawer = reactive({ open: false, panelId: '' })

/** 贡献槽位（仅已启用插件的内容会写入这里，视图直接消费） */
const slots = reactive({
  nav: [],
  views: {},
  panels: {},
  fileActions: [],
  headerActions: [],
  settings: []
})

export const pluginNav = slots.nav
export const views = slots.views
export const drawerPanels = slots.panels
export const fileActions = slots.fileActions
export const headerActions = slots.headerActions
export const settingsSections = slots.settings

/** 已注册插件列表：[{ id, name, description, version, icon, author, homepage, tags, builtin, remote, system, defaultEnabled, enabled, status, error }] */
export const plugins = reactive([])

/** 暴露给商店插件的 Vue 运行时（远程模块无法裸导入 'vue'，统一从 ctx.vue 取） */
const vueRuntime = Object.freeze({
  h,
  ref,
  reactive,
  computed,
  watch,
  onMounted,
  onBeforeUnmount,
  nextTick,
  defineComponent,
  Fragment
})

const defs = new Map()
const runtimes = new Map()
let installed = false

function readPrefs() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' ? parsed : {}
  } catch {
    return {}
  }
}

function writePrefsMap(map) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(map))
  } catch {
    /* 私密模式 / 存储不可用时忽略 */
  }
}

function writePrefs() {
  const out = {}
  for (const p of plugins) out[p.id] = !!p.enabled
  writePrefsMap(out)
}

function readInstalled() {
  try {
    const raw = localStorage.getItem(INSTALLED_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {}
  } catch {
    return {}
  }
}

function writeInstalled(map) {
  try {
    localStorage.setItem(INSTALLED_KEY, JSON.stringify(map))
  } catch {
    throw new Error('本机存储空间不足，无法保存插件')
  }
}

function currentHash() {
  return typeof location === 'undefined' ? '' : location.hash.slice(1)
}

function findPlugin(id) {
  return plugins.find(p => p.id === id) || null
}

function pluginDataPrefix(id) {
  return `${DATA_PREFIX}${id}.`
}

function clearPluginData(id) {
  const prefix = pluginDataPrefix(id)
  try {
    const keys = []
    for (let i = 0; i < localStorage.length; i += 1) {
      const k = localStorage.key(i)
      if (k && k.startsWith(prefix)) keys.push(k)
    }
    for (const k of keys) localStorage.removeItem(k)
  } catch {
    /* ignore */
  }
}

/** 插件命名空间存储：localStorage['ty.plugin.data.<插件 id>.<key>']（JSON 序列化） */
function createPluginStorage(id) {
  const prefix = pluginDataPrefix(id)
  const full = (k) => prefix + String(k)
  return {
    get(k, fallback = null) {
      try {
        const raw = localStorage.getItem(full(k))
        return raw == null ? fallback : JSON.parse(raw)
      } catch {
        return fallback
      }
    },
    set(k, value) {
      try {
        localStorage.setItem(full(k), JSON.stringify(value))
        return true
      } catch {
        return false
      }
    },
    remove(k) {
      try {
        localStorage.removeItem(full(k))
      } catch {
        /* ignore */
      }
    },
    clear() {
      clearPluginData(id)
    }
  }
}

// ---------- ctx 工厂（带暂存区，成功后才提交） ----------
function createCtx(def) {
  const staged = []
  const disposers = []

  function removeRecord(rec) {
    const bucket = slots[rec.slot]
    if (Array.isArray(bucket)) {
      const i = bucket.indexOf(rec.item)
      if (i >= 0) bucket.splice(i, 1)
    } else if (bucket[rec.key] === rec.item) {
      delete bucket[rec.key]
    }
  }

  function stage(slot, key, item) {
    const rec = { slot, key, item, committed: false, cancelled: false }
    staged.push(rec)
    return function unregister() {
      if (rec.cancelled) return
      rec.cancelled = true
      if (rec.committed) removeRecord(rec)
    }
  }

  const noop = () => {}

  // 向页面注入插件样式，停用 / 卸载时自动移除
  function injectStyle(css) {
    if (typeof document === 'undefined' || typeof css !== 'string' || !css.trim()) return noop
    const el = document.createElement('style')
    el.setAttribute('data-plugin-id', def.id)
    el.textContent = css
    document.head.appendChild(el)
    let removed = false
    const remove = () => {
      if (removed) return
      removed = true
      el.remove()
    }
    disposers.push(remove)
    return remove
  }

  const ctx = {
    registerNav(o = {}) {
      const key = o.key ? String(o.key) : ''
      if (!key) return noop
      return stage('nav', key, {
        key,
        label: o.label ? String(o.label) : key,
        icon: normalizeIcon(o.icon),
        order: Number.isFinite(o.order) ? o.order : 100,
        pluginId: def.id
      })
    },
    registerView(o = {}) {
      const key = o.key ? String(o.key) : ''
      if (!key || !o.component) return noop
      return stage('views', key, {
        component: markRaw(o.component),
        title: o.title ? String(o.title) : key,
        pluginId: def.id
      })
    },
    registerDrawerPanel(o = {}) {
      const id = o.id ? String(o.id) : ''
      if (!id || !o.component) return noop
      return stage('panels', id, {
        id,
        title: o.title ? String(o.title) : id,
        component: markRaw(o.component),
        pluginId: def.id
      })
    },
    registerFileAction(o = {}) {
      const id = o.id ? String(o.id) : ''
      if (!id || typeof o.run !== 'function') return noop
      return stage('fileActions', id, {
        id,
        label: o.label ? String(o.label) : id,
        when: typeof o.when === 'function' ? o.when : null,
        run: o.run,
        pluginId: def.id
      })
    },
    registerHeaderAction(o = {}) {
      const id = o.id ? String(o.id) : ''
      if (!id || typeof o.run !== 'function') return noop
      return stage('headerActions', id, {
        id,
        label: o.label ? String(o.label) : id,
        icon: normalizeIcon(o.icon),
        run: o.run,
        pluginId: def.id
      })
    },
    registerSettingsSection(o = {}) {
      const id = o.id ? String(o.id) : ''
      if (!id || !o.component) return noop
      return stage('settings', id, {
        id,
        title: o.title ? String(o.title) : '',
        component: markRaw(o.component),
        pluginId: def.id
      })
    },
    openDrawer(panelId) {
      openDrawer(panelId)
    },
    closeDrawer() {
      closeDrawer()
    },
    toast(message, level) {
      return pushToast(message, level)
    },
    api,
    vue: vueRuntime,
    storage: createPluginStorage(def.id),
    injectStyle,
    onDispose(fn) {
      if (typeof fn === 'function') disposers.push(fn)
    }
  }

  return {
    ctx,
    disposers,
    commit() {
      for (const rec of staged) {
        if (rec.cancelled) continue
        const bucket = slots[rec.slot]
        if (Array.isArray(bucket)) bucket.push(rec.item)
        else bucket[rec.key] = rec.item
        rec.committed = true
      }
    }
  }
}

// ---------- 生命周期 ----------
function activate(id) {
  const rec = findPlugin(id)
  const def = defs.get(id)
  if (!rec || !def) return false
  if (rec.status === 'active') return true
  rec.error = ''
  const built = createCtx(def)
  let cleanup
  try {
    cleanup = typeof def.activate === 'function' ? def.activate(built.ctx) : undefined
  } catch (e) {
    // 事务回滚：暂存区从未提交，直接丢弃即可
    rec.status = 'error'
    rec.error = (e && e.message) ? String(e.message) : '插件激活失败'
    return false
  }
  if (typeof cleanup === 'function') built.disposers.push(cleanup)
  built.commit()
  runtimes.set(id, { disposers: built.disposers })
  rec.status = 'active'
  return true
}

function purge(id) {
  for (const name of ['nav', 'fileActions', 'headerActions', 'settings']) {
    const arr = slots[name]
    for (let i = arr.length - 1; i >= 0; i -= 1) {
      if (arr[i].pluginId === id) arr.splice(i, 1)
    }
  }
  for (const key of Object.keys(slots.views)) {
    if (slots.views[key].pluginId === id) delete slots.views[key]
  }
  for (const key of Object.keys(slots.panels)) {
    if (slots.panels[key].pluginId === id) {
      delete slots.panels[key]
      if (drawer.panelId === key) {
        drawer.open = false
        drawer.panelId = ''
      }
    }
  }
}

function teardown(id) {
  const rt = runtimes.get(id)
  if (rt) {
    runtimes.delete(id)
    for (const fn of rt.disposers) {
      try {
        fn()
      } catch (e) {
        console.warn(`[plugins] 插件 ${id} 清理时出错`, e)
      }
    }
  }
  purge(id)
}

/** 某插件贡献的视图 key 列表（供插件中心「打开」入口等判断插件是否注册了专属页面） */
export function pluginViewKeys(id) {
  return Object.keys(slots.views).filter(k => slots.views[k].pluginId === id)
}

// ---------- 对外 API ----------
export function registerPlugin(def) {
  if (!def || !def.id) return null
  const existing = findPlugin(def.id)
  if (existing) return existing

  const rec = {
    id: def.id,
    name: def.name ? String(def.name) : def.id,
    description: def.description ? String(def.description) : '',
    version: def.version ? String(def.version) : '',
    icon: normalizeIcon(def.icon),
    author: def.author ? String(def.author) : '',
    homepage: def.homepage ? String(def.homepage) : '',
    tags: Array.isArray(def.tags) ? def.tags.map(String) : [],
    builtin: !!def.builtin,
    remote: !!def.remote,
    system: !!def.system,
    defaultEnabled: !!def.defaultEnabled,
    enabled: false,
    status: 'idle',
    error: ''
  }
  const prefs = readPrefs()
  const stored = prefs[def.id]
  rec.enabled = typeof stored === 'boolean' ? stored : (rec.defaultEnabled && (rec.builtin || rec.remote))

  defs.set(def.id, def)
  plugins.push(rec)
  if (rec.enabled) activate(def.id)
  return rec
}

export function enablePlugin(id) {
  const rec = findPlugin(id)
  if (!rec) return false
  rec.enabled = true
  writePrefs()
  const ok = activate(id)
  if (ok) pushToast(`已启用 ${rec.name}`)
  return ok
}

export function disablePlugin(id) {
  const rec = findPlugin(id)
  if (!rec) return
  const viewKeys = pluginViewKeys(id)
  rec.enabled = false
  writePrefs()
  teardown(id)
  rec.status = 'idle'
  rec.error = ''
  // 当前视图属于该插件时退回文件页（App 也会依据 views 变化兜底同步）
  if (viewKeys.includes(currentHash())) {
    try {
      history.replaceState(null, '', '#files')
    } catch {
      /* ignore */
    }
  }
  pushToast(`已停用 ${rec.name}`)
}

export function retryPlugin(id) {
  const rec = findPlugin(id)
  if (!rec) return false
  if (rec.status === 'active') return true
  rec.enabled = true
  writePrefs()
  return activate(id)
}

export function openDrawer(panelId) {
  if (!panelId) return
  if (!slots.panels[panelId]) return
  drawer.panelId = panelId
  drawer.open = true
}

export function closeDrawer() {
  drawer.open = false
}

/** 打开某插件贡献的抽屉面板：优先按面板 id，其次按插件 id 找它的第一个面板 */
export function openPluginDrawer(id) {
  if (!id) return
  if (slots.panels[id]) {
    openDrawer(id)
    return
  }
  const panel = Object.values(slots.panels).find(p => p.pluginId === id)
  if (panel) openDrawer(panel.id)
}

/** 已启用且激活成功的插件 */
export const enabledPlugins = computed(() => plugins.filter(p => p.enabled && p.status === 'active'))

/** 已启用插件贡献的扩展导航项（按 order 升序） */
export const extensionNav = computed(() => {
  const alive = new Set(enabledPlugins.value.map(p => p.id))
  return slots.nav
    .filter(item => alive.has(item.pluginId))
    .slice()
    .sort((a, b) => (a.order - b.order) || a.label.localeCompare(b.label))
})

/** 内置插件安装（App 启动时调用一次，幂等） */
export function installBuiltinPlugins() {
  if (installed) return
  installed = true
  registerPlugin(capacityPlugin)
  registerPlugin(musicServerPlugin)
}

// ---------- 商店插件：安装 / 恢复 / 卸载 ----------
function pickActivate(mod) {
  if (!mod) return null
  if (typeof mod.activate === 'function') return mod.activate
  if (typeof mod.default === 'function') return mod.default
  if (mod.default && typeof mod.default.activate === 'function') return mod.default.activate
  return null
}

async function importRemoteModule(code) {
  const moduleUrl = URL.createObjectURL(new Blob([code], { type: 'text/javascript' }))
  let mod
  try {
    mod = await import(/* @vite-ignore */ moduleUrl)
  } catch (e) {
    URL.revokeObjectURL(moduleUrl)
    throw new Error(`插件脚本加载失败：${e?.message || e}`)
  }
  const activateFn = pickActivate(mod)
  if (!activateFn) {
    URL.revokeObjectURL(moduleUrl)
    throw new Error('插件入口必须导出 activate(ctx) 函数')
  }
  return { moduleUrl, activateFn }
}

async function verifySha256(code, expected) {
  // 非安全上下文（如局域网 http）拿不到 crypto.subtle 时跳过硬校验
  if (typeof crypto === 'undefined' || !crypto.subtle) return
  let buf
  try {
    buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(code))
  } catch {
    return
  }
  const hex = [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('')
  if (hex !== expected) throw new Error('插件文件完整性校验失败（SHA-256 不匹配），已取消安装')
}

/**
 * 安装（或更新）商店插件。
 * 成功返回插件记录；失败抛出带中文说明的 Error（不会留下半个插件）。
 * @param {{ manifest: object, code: string, sourceUrl?: string }} pkg
 */
export async function installRemotePlugin({ manifest, code, sourceUrl = '' } = {}) {
  const m = normalizeManifest(manifest)
  if (typeof code !== 'string' || !code.trim()) throw new Error('插件代码为空')
  if (new TextEncoder().encode(code).length > MAX_PLUGIN_BYTES) {
    throw new Error('插件代码超过 300 KB 上限，已取消安装')
  }
  if (m.sha256) await verifySha256(code, m.sha256)

  const existing = findPlugin(m.id)
  if (existing && existing.builtin) throw new Error(`插件 id「${m.id}」与内置插件冲突，无法安装`)

  const { moduleUrl, activateFn } = await importRemoteModule(code)
  const def = {
    id: m.id,
    name: m.name,
    description: m.description,
    version: m.version,
    author: m.author,
    homepage: m.homepage,
    tags: m.tags,
    icon: m.icon,
    builtin: false,
    remote: true,
    defaultEnabled: true,
    moduleUrl,
    activate: (ctx) => activateFn(ctx)
  }

  // 先落盘（失败则不触碰运行时）
  const map = readInstalled()
  const now = new Date().toISOString()
  map[m.id] = {
    manifest: { ...m },
    code,
    sourceUrl: sourceUrl || '',
    installedAt: map[m.id]?.installedAt || now,
    updatedAt: now
  }
  try {
    writeInstalled(map)
  } catch (e) {
    URL.revokeObjectURL(moduleUrl)
    throw e
  }

  if (existing) {
    const oldUrl = defs.get(m.id)?.moduleUrl
    teardown(m.id)
    if (oldUrl) {
      try {
        URL.revokeObjectURL(oldUrl)
      } catch {
        /* ignore */
      }
    }
    existing.name = def.name
    existing.description = def.description
    existing.version = def.version
    existing.author = def.author
    existing.homepage = def.homepage
    existing.tags = def.tags
    existing.icon = normalizeIcon(def.icon)
    existing.error = ''
    existing.status = 'idle'
    defs.set(m.id, def)
    if (existing.enabled) activate(m.id)
    return existing
  }

  // 新安装：默认启用（即使之前残留过同 id 的关闭偏好）
  const prefs = readPrefs()
  prefs[m.id] = true
  writePrefsMap(prefs)
  defs.set(m.id, def)
  return registerPlugin(def)
}

/** 启动时恢复本地已安装的商店插件（在 App 挂载前调用，保证刷新/直达插件视图可用） */
export async function restoreInstalledPlugins() {
  const map = readInstalled()
  const entries = Object.entries(map).sort((a, b) =>
    String(a[1]?.installedAt || '').localeCompare(String(b[1]?.installedAt || ''))
  )
  for (const [key, pkg] of entries) {
    let manifest = null
    try {
      manifest = normalizeManifest(pkg?.manifest || {})
      if (typeof pkg?.code !== 'string' || !pkg.code.trim()) throw new Error('插件代码缺失')
      if (findPlugin(manifest.id)) continue
      const { moduleUrl, activateFn } = await importRemoteModule(pkg.code)
      registerPlugin({
        ...manifest,
        builtin: false,
        remote: true,
        defaultEnabled: true,
        moduleUrl,
        activate: (ctx) => activateFn(ctx)
      })
    } catch (e) {
      console.warn(`[plugins] 恢复插件 ${key} 失败：`, e)
      const fallback = manifest || {
        id: key,
        name: key,
        version: '0.0.0',
        description: '',
        author: '',
        homepage: '',
        tags: [],
        icon: []
      }
      if (findPlugin(fallback.id)) continue
      const rec = registerPlugin({
        ...fallback,
        builtin: false,
        remote: true,
        defaultEnabled: false,
        activate() {
          throw new Error('插件加载失败，请卸载后从商店重新安装')
        }
      })
      if (rec && rec.status !== 'error') {
        rec.enabled = true
        rec.status = 'error'
        rec.error = '插件加载失败，请卸载后从商店重新安装'
      }
    }
  }
}

/** 卸载商店插件：注销贡献、删除本地包与插件数据。内置插件不可卸载（抛错） */
export function uninstallPlugin(id) {
  const rec = findPlugin(id)
  if (!rec) return false
  if (rec.builtin) throw new Error('内置插件不可卸载，只能停用')
  const viewKeys = pluginViewKeys(id)
  teardown(id)
  const def = defs.get(id)
  if (def?.moduleUrl) {
    try {
      URL.revokeObjectURL(def.moduleUrl)
    } catch {
      /* ignore */
    }
  }
  defs.delete(id)
  const i = plugins.indexOf(rec)
  if (i >= 0) plugins.splice(i, 1)

  const prefs = readPrefs()
  delete prefs[id]
  writePrefsMap(prefs)

  const map = readInstalled()
  if (Object.prototype.hasOwnProperty.call(map, id)) {
    delete map[id]
    try {
      localStorage.setItem(INSTALLED_KEY, JSON.stringify(map))
    } catch (e) {
      console.warn('[plugins] 更新已安装记录失败', e)
    }
  }
  clearPluginData(id)

  if (viewKeys.includes(currentHash())) {
    try {
      history.replaceState(null, '', '#files')
    } catch {
      /* ignore */
    }
  }
  pushToast(`已卸载 ${rec.name}`)
  return true
}
