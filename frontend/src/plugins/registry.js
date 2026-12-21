// 插件注册表（模块级单例）
//
// 设计要点：
//  - 贡献（nav / view / drawerPanel / fileAction / headerAction / settingsSection）只在 activate 成功后提交；
//    activate 抛错则整批丢弃并把插件标记为 error —— 不会产生任何「半注册」贡献。
//  - enabled 状态持久化在 localStorage['ty.plugins.v1'] = { [id]: boolean }；
//    未记录时默认关闭，只有 builtin + defaultEnabled 的核心插件默认开启（容量插件）。
//  - 停用会真正注销全部贡献（含插件自己 onDispose / activate 返回的清理函数），
//    并在当前 hash 指向该插件视图时回到 #files；其抽屉打开时一并关闭。
import { computed, markRaw, reactive } from 'vue'
import { api } from '../api'
import { toast as pushToast } from '../store/toast'
import { capacityPlugin } from './builtin/capacity'

const STORAGE_KEY = 'ty.plugins.v1'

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

/** 已注册插件列表：[{ id, name, description, version, icon, builtin, system, defaultEnabled, enabled, status, error }] */
export const plugins = reactive([])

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

function writePrefs() {
  try {
    const out = {}
    for (const p of plugins) out[p.id] = !!p.enabled
    localStorage.setItem(STORAGE_KEY, JSON.stringify(out))
  } catch {
    /* 私密模式 / 存储不可用时忽略 */
  }
}

function currentHash() {
  return typeof location === 'undefined' ? '' : location.hash.slice(1)
}

function normalizeIcon(icon) {
  if (!icon) return []
  if (Array.isArray(icon)) return icon.filter(d => typeof d === 'string' && d)
  return typeof icon === 'string' ? [icon] : []
}

function findPlugin(id) {
  return plugins.find(p => p.id === id) || null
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

function pluginViewKeys(id) {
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
    builtin: !!def.builtin,
    system: !!def.system,
    defaultEnabled: !!def.defaultEnabled,
    enabled: false,
    status: 'idle',
    error: ''
  }
  const prefs = readPrefs()
  const stored = prefs[def.id]
  rec.enabled = typeof stored === 'boolean' ? stored : (rec.defaultEnabled && rec.builtin)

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
}
