<template>
  <div ref="rootEl" class="page-body plugin-center">
    <p class="lede">启用、停用或卸载扩展能力，或从 GitHub 插件商店安装新插件。</p>

    <div class="tabs" role="tablist" aria-label="插件管理">
      <button
        id="pc-tab-installed"
        ref="tabInstalledEl"
        type="button"
        role="tab"
        class="tab"
        :class="{ on: tab === 'installed' }"
        :aria-selected="tab === 'installed'"
        :tabindex="tab === 'installed' ? 0 : -1"
        aria-controls="pc-panel-installed"
        @click="setTab('installed')"
        @keydown="onTabKey($event, 'installed')"
      >
        已安装
        <span class="tab-count">{{ plugins.length }}</span>
      </button>
      <button
        id="pc-tab-store"
        ref="tabStoreEl"
        type="button"
        role="tab"
        class="tab"
        :class="{ on: tab === 'store' }"
        :aria-selected="tab === 'store'"
        :tabindex="tab === 'store' ? 0 : -1"
        aria-controls="pc-panel-store"
        @click="setTab('store')"
        @keydown="onTabKey($event, 'store')"
      >
        插件商店
        <span v-if="storeState.loaded" class="tab-count">{{ storeState.items.length }}</span>
      </button>
    </div>

    <!-- 已安装 -->
    <section
      v-if="tab === 'installed'"
      id="pc-panel-installed"
      class="panel"
      role="tabpanel"
      aria-labelledby="pc-tab-installed"
    >
      <div v-if="!plugins.length" class="empty">
        <span class="empty-icon" aria-hidden="true">
          <svg viewBox="0 0 24 24">
            <path :d="FALLBACK_ICON[0]" />
          </svg>
        </span>
        <div>
          <p class="empty-title">还没有安装插件</p>
          <p class="empty-sub">到「插件商店」安装扩展，或启用内置插件</p>
        </div>
      </div>

      <div v-else class="l2 list" role="list">
        <div v-for="p in plugins" :key="p.id" class="prow" role="listitem">
          <span class="picon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <path v-for="(d, i) in (p.icon.length ? p.icon : FALLBACK_ICON)" :key="i" :d="d" />
            </svg>
          </span>

          <div class="pmeta">
            <div class="ptitle">
              <span class="pname">{{ p.name }}</span>
              <span v-if="p.version" class="pver">v{{ p.version }}</span>
              <span class="ptag" :class="p.builtin ? 'builtin' : 'store'">{{ p.builtin ? '内置' : '商店' }}</span>
              <span v-if="updatableIds[p.id]" class="ptag accent">可更新至 v{{ updatableIds[p.id] }}</span>
            </div>
            <p class="pdesc" :title="p.description">{{ p.description || '未提供说明' }}</p>
            <p v-if="!p.builtin && p.homepage" class="pby">
              <span v-if="p.author">{{ p.author }}</span>
              <a :href="p.homepage" target="_blank" rel="noopener">插件主页</a>
            </p>
            <p v-if="p.status === 'error'" class="perr-line" :title="p.error">{{ p.error || '插件加载失败' }}</p>
          </div>

          <div class="pact">
            <button
              v-if="p.status !== 'error' && viewKeyOf(p)"
              type="button"
              class="ghost sm open-btn"
              :aria-label="`打开 ${p.name}`"
              @click="openView(p)"
            >
              打开
              <svg class="icon open-ic" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M5 12h13M12 6l6 6-6 6" />
              </svg>
            </button>
            <template v-if="p.status === 'error'">
              <span class="perr">加载失败</span>
              <button type="button" class="ghost sm" :aria-label="`重试加载 ${p.name}`" @click="retry(p)">重试</button>
            </template>
            <button
              v-else
              type="button"
              role="switch"
              :aria-checked="p.enabled"
              :aria-label="`启用 ${p.name}`"
              class="switch"
              :class="{ on: p.enabled }"
              @click="toggle(p)"
            >{{ p.enabled ? '已启用' : '启用' }}</button>
            <button
              v-if="p.remote"
              type="button"
              class="ghost sm uninstall-btn"
              :aria-label="`卸载 ${p.name}`"
              @click="openUninstall(p)"
            >卸载</button>
          </div>
        </div>
      </div>
    </section>

    <!-- 插件商店 -->
    <section
      v-else
      id="pc-panel-store"
      class="panel"
      role="tabpanel"
      aria-labelledby="pc-tab-store"
    >
      <div class="store-bar">
        <label class="search">
          <svg class="search-ic" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="11" cy="11" r="6.5" />
            <path d="m16 16 4 4" />
          </svg>
          <input
            v-model="query"
            type="search"
            placeholder="搜索插件名称、说明或标签"
            aria-label="搜索商店插件"
            autocomplete="off"
          />
        </label>
        <button type="button" class="ghost sm" :disabled="storeState.loading" @click="refreshStore">
          {{ storeState.loading ? '刷新中…' : '刷新' }}
        </button>
        <button type="button" class="ghost sm" @click="openSourceDialog">商店源</button>
      </div>

      <p class="store-source">
        <span>商店托管在 GitHub：<a :href="STORE_REPO_URL" target="_blank" rel="noopener">plugin-store 仓库目录</a>，不可用时自动回退本机内置镜像</span>
        <span class="source-cur" :title="storeState.sourceUsed || storeSources()[0]">当前源：{{ sourceText }}</span>
      </p>

      <div v-if="storeState.error && storeState.loaded" class="store-warn" role="alert">
        <span>刷新失败，当前显示上次结果：{{ storeState.error }}</span>
        <button type="button" class="ghost sm" :disabled="storeState.loading" @click="refreshStore">重试</button>
      </div>

      <div v-if="storeState.loading && !storeState.loaded" class="store-state" role="status">
        <span class="spinner" aria-hidden="true"></span>
        <span>正在加载插件商店…</span>
      </div>

      <div v-else-if="storeState.error && !storeState.loaded" class="store-state err" role="alert">
        <div class="state-icon" aria-hidden="true">!</div>
        <div class="state-text">
          <p class="state-title">无法加载插件商店</p>
          <p class="state-sub">{{ storeState.error }}</p>
        </div>
        <div class="state-actions">
          <button type="button" class="primary sm" :disabled="storeState.loading" @click="refreshStore">重试</button>
          <button type="button" class="ghost sm" @click="openSourceDialog">更换商店源</button>
        </div>
      </div>

      <template v-else-if="storeState.loaded">
        <div v-if="!filteredStore.length" class="empty">
          <span class="empty-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <circle cx="11" cy="11" r="6.5" />
              <path d="m16 16 4 4" />
            </svg>
          </span>
          <div>
            <p class="empty-title">{{ query.trim() ? '没有匹配的插件' : '商店里还没有插件' }}</p>
            <p class="empty-sub">
              {{ query.trim() ? '换个关键词试试' : '在 GitHub 仓库的 plugin-store/ 中添加插件后刷新即可' }}
            </p>
          </div>
        </div>

        <div v-else class="store-grid" role="list">
          <article v-for="item in filteredStore" :key="item.id" class="card" role="listitem">
            <div class="card-head">
              <span class="picon" aria-hidden="true">
                <svg viewBox="0 0 24 24">
                  <path v-for="(d, i) in (item.icon.length ? item.icon : FALLBACK_ICON)" :key="i" :d="d" />
                </svg>
              </span>
              <div class="card-title">
                <span class="pname">{{ item.name }}</span>
                <span class="pver">v{{ item.version }}</span>
              </div>
              <span v-if="statusOf(item) === 'installed'" class="ptag ok">已安装</span>
              <span v-else-if="statusOf(item) === 'update'" class="ptag accent">可更新</span>
              <span v-else-if="statusOf(item) === 'reinstall'" class="ptag danger">需重装</span>
            </div>

            <p class="card-desc">{{ item.description || '未提供说明' }}</p>

            <div v-if="item.tags.length" class="card-tags">
              <span v-for="t in item.tags" :key="t" class="tag">{{ t }}</span>
            </div>

            <div class="card-foot">
              <span class="card-author" :title="item.author">{{ item.author || '匿名作者' }}</span>
              <div class="card-act">
                <button v-if="statusOf(item) === 'installed'" type="button" class="ghost sm" disabled>已安装</button>
                <button
                  v-else
                  type="button"
                  class="primary sm"
                  :disabled="!!storeState.busy[item.id]"
                  @click="install(item)"
                >{{ actionLabel(item) }}</button>
              </div>
            </div>

            <p v-if="storeState.errors[item.id]" class="card-err" role="alert">{{ storeState.errors[item.id] }}</p>
          </article>
        </div>
      </template>
    </section>

    <!-- 弹窗：卸载确认 / 商店源 -->
    <Teleport to="body">
      <div v-if="modal" class="modal-backdrop" @mousedown.self="closeModal">
        <div
          class="modal"
          :class="{ 'modal-sm': modal.type === 'uninstall' }"
          role="dialog"
          aria-modal="true"
          :aria-label="modalTitle"
          @keydown.tab="trapTab"
        >
          <header class="modal-head">
            <h2 class="modal-title">{{ modalTitle }}</h2>
            <button type="button" class="modal-x ghost" aria-label="关闭" @click="closeModal">
              <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6 6l12 12M18 6 6 18" />
              </svg>
            </button>
          </header>

          <template v-if="modal.type === 'uninstall'">
            <div class="modal-body">
              <p class="modal-text">确定卸载「<strong>{{ modal.plugin.name }}</strong>」吗？</p>
              <p class="modal-sub">
                将移除该插件及其贡献的菜单、视图或按钮，并清除它在浏览器中保存的数据；卸载后可随时从插件商店重新安装。
              </p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" @click="closeModal">取消</button>
              <button type="button" class="danger-solid" @click="confirmUninstall">卸载</button>
            </footer>
          </template>

          <template v-else>
            <div class="modal-body">
              <label class="field-label" for="pc-source-input">商店索引地址（store.json）</label>
              <input
                id="pc-source-input"
                ref="sourceInputEl"
                v-model="sourceInput"
                class="field-input"
                type="url"
                autocomplete="off"
                spellcheck="false"
                placeholder="https://raw.githubusercontent.com/…/plugin-store/store.json"
                @keydown.enter.prevent="saveSource"
              />
              <p class="modal-sub">
                留空保存则恢复默认源（GitHub 镜像 {{ hostOf(DEFAULT_STORE_SOURCES[0]) }}、{{ hostOf(DEFAULT_STORE_SOURCES[1]) }} 与本机内置镜像）。
                本地调试可填写 <code>http://127.0.0.1:8091/store.json</code>。
              </p>
              <p v-if="sourceError" class="modal-error" role="alert">{{ sourceError }}</p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" @click="useDefaultSource">恢复默认</button>
              <button type="button" class="ghost" @click="closeModal">取消</button>
              <button type="button" class="primary" @click="saveSource">保存并加载</button>
            </footer>
          </template>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<script>
// 模块级变量：记录离开插件中心时的滚动位置，返回时恢复（视图被 v-if 卸载，组件内状态不保留）
let savedScrollTop = 0
</script>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { compareVersions } from '../plugins/manifest'
import { disablePlugin, enablePlugin, pluginViewKeys, plugins, retryPlugin } from '../plugins/registry'
import {
  DEFAULT_STORE_SOURCES,
  STORE_REPO_URL,
  hostOf,
  installFromStore,
  loadStore,
  resetStoreSource,
  setStoreSource,
  storeSources,
  storeState,
  storeStatusOf,
  uninstallById
} from '../plugins/store'
import { pushEsc } from '../store/shell'

const FALLBACK_ICON = [
  'M10 4.5a1.5 1.5 0 0 1 3 0V6h2.5A1.5 1.5 0 0 1 17 7.5V10h1.5a1.5 1.5 0 0 1 0 3H17v2.5a1.5 1.5 0 0 1-1.5 1.5H13v-1.5a1.5 1.5 0 0 0-3 0V17H7.5A1.5 1.5 0 0 1 6 15.5V13H4.5a1.5 1.5 0 0 1 0-3H6V7.5A1.5 1.5 0 0 1 7.5 6H10V4.5Z'
]
const TABS = ['installed', 'store']

const tab = ref('installed')
const query = ref('')
const tabInstalledEl = ref(null)
const tabStoreEl = ref(null)
const rootEl = ref(null)

onMounted(() => {
  // 返回插件中心：恢复上次离开时的滚动位置
  nextTick(() => {
    if (rootEl.value && savedScrollTop > 0) rootEl.value.scrollTop = savedScrollTop
  })
})

onBeforeUnmount(() => {
  // 离开插件中心（如点「打开」进入插件专属页）：记录当前滚动位置
  if (rootEl.value) savedScrollTop = rootEl.value.scrollTop
  if (offEsc) {
    offEsc()
    offEsc = null
  }
})

// ---- 弹窗（卸载确认 / 商店源）----
const modal = ref(null)
const sourceInput = ref('')
const sourceInputEl = ref(null)
const sourceError = ref('')
let offEsc = null

const modalTitle = computed(() => {
  const m = modal.value
  if (!m) return ''
  return m.type === 'uninstall' ? '卸载插件' : '商店源'
})

// ---- 已安装 ----
const updatableIds = computed(() => {
  const out = {}
  if (!storeState.loaded) return out
  for (const item of storeState.items) {
    const inst = plugins.find((p) => p.id === item.id)
    if (inst && inst.status !== 'error' && compareVersions(item.version, inst.version) > 0) {
      out[inst.id] = item.version
    }
  }
  return out
})

function toggle(p) {
  if (p.enabled) disablePlugin(p.id)
  else enablePlugin(p.id)
}

function retry(p) {
  retryPlugin(p.id)
}

// ---- 「打开」专属页入口：仅注册了 view 的插件显示，点击立即导航 ----
function viewKeyOf(p) {
  return pluginViewKeys(p.id)[0] || ''
}
function openView(p) {
  const key = viewKeyOf(p)
  if (key) location.hash = '#' + key
}

function openUninstall(p) {
  if (!p || p.builtin) return
  openModal({ type: 'uninstall', plugin: p })
}

function confirmUninstall() {
  const p = modal.value?.plugin
  if (!p) return
  if (uninstallById(p.id)) closeModal()
}

// ---- 商店 ----
const filteredStore = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return storeState.items
  return storeState.items.filter((item) =>
    [item.name, item.description, item.author, ...(item.tags || [])]
      .join(' ')
      .toLowerCase()
      .includes(q)
  )
})

const sourceText = computed(() => hostOf(storeState.sourceUsed || storeSources()[0]))

function statusOf(item) {
  return storeStatusOf(item)
}

function actionLabel(item) {
  const busy = storeState.busy[item.id]
  if (busy === 'updating') return '更新中…'
  if (busy === 'installing') return '安装中…'
  const status = storeStatusOf(item)
  if (status === 'update') return '更新'
  if (status === 'reinstall') return '重新安装'
  return '安装'
}

async function install(item) {
  await installFromStore(item)
}

function refreshStore() {
  loadStore({ force: true })
}

function setTab(next) {
  if (tab.value === next) return
  tab.value = next
  if (next === 'store') loadStore()
}

function onTabKey(e, current) {
  const i = TABS.indexOf(current)
  let next = -1
  if (e.key === 'ArrowRight') next = (i + 1) % TABS.length
  else if (e.key === 'ArrowLeft') next = (i - 1 + TABS.length) % TABS.length
  else if (e.key === 'Home') next = 0
  else if (e.key === 'End') next = TABS.length - 1
  if (next < 0 || next === i) return
  e.preventDefault()
  setTab(TABS[next])
  nextTick(() => {
    ;(next === 0 ? tabInstalledEl.value : tabStoreEl.value)?.focus?.()
  })
}

watch(tab, (t) => {
  if (t === 'store') loadStore()
})

// ---- 弹窗管理 ----
function openModal(next) {
  modal.value = next
  if (offEsc) offEsc()
  offEsc = pushEsc(() => closeModal())
  nextTick(() => {
    if (next.type === 'source') sourceInputEl.value?.focus?.()
    else document.querySelector('.modal .modal-x')?.focus?.()
  })
}

function closeModal() {
  modal.value = null
  sourceError.value = ''
  if (offEsc) {
    offEsc()
    offEsc = null
  }
}

function openSourceDialog() {
  sourceInput.value = storeState.customSource || ''
  sourceError.value = ''
  openModal({ type: 'source' })
}

function saveSource() {
  try {
    setStoreSource(sourceInput.value)
    closeModal()
  } catch (e) {
    sourceError.value = e?.message || '商店地址无效'
  }
}

function useDefaultSource() {
  resetStoreSource()
  closeModal()
}

function trapTab(e) {
  const root = e.currentTarget
  if (!root) return
  const nodes = [...root.querySelectorAll('button:not(:disabled), input:not(:disabled), [href], [tabindex]:not([tabindex="-1"])')]
    .filter((el) => el.offsetParent !== null)
  if (!nodes.length) return
  const first = nodes[0]
  const last = nodes[nodes.length - 1]
  if (e.shiftKey && document.activeElement === first) {
    e.preventDefault()
    last.focus()
  } else if (!e.shiftKey && document.activeElement === last) {
    e.preventDefault()
    first.focus()
  }
}
</script>

<style scoped>
.plugin-center { display: block; }

.lede { font-size: var(--fs-2); line-height: 1.55; color: var(--text-2); margin-bottom: 14px; }

/* ---- 页签：Phase 1 §4.9 分段控件（--fill-2 轨道 + --surface 选中段 + --shadow-1）---- */
.tabs {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  margin-bottom: 14px;
  border-radius: 8px;
  background: var(--fill-2);
}
.tab {
  height: 28px;
  padding: 0 13px;
  border: none;
  border-radius: var(--radius-s);
  background: transparent;
  box-shadow: none;
  font-size: var(--fs-2);
  font-weight: var(--fw-medium);
  color: var(--text-2);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease),
    box-shadow var(--dur-1) var(--ease);
}
.tab:hover { background: transparent; color: var(--text-1); box-shadow: none; }
.tab.on {
  background: var(--surface);
  color: var(--text-1);
  font-weight: var(--fw-semibold);
  box-shadow: var(--shadow-1);
  transition-duration: var(--dur-2);
}
.tab-count {
  min-width: 18px;
  height: 18px;
  padding: 0 5px;
  border-radius: 999px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: var(--fs-1);
  font-weight: var(--fw-semibold);
  font-variant-numeric: tabular-nums;
  background: transparent;
  color: var(--text-3);
}
.tab.on .tab-count { background: var(--accent-soft); color: var(--accent-strong); }

.panel { min-height: 120px; }

/* ---- 已安装列表 ---- */
.list { display: flex; flex-direction: column; }

.prow {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 68px;
  padding: 13px 16px;
  border-bottom: 1px solid var(--separator);
}
.prow:last-child { border-bottom: none; }

.picon {
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border-radius: var(--radius-m);
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.picon svg {
  width: 19px;
  height: 19px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.pmeta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.ptitle { display: flex; align-items: center; gap: 7px; min-width: 0; flex-wrap: wrap; }
.pname { font-size: var(--fs-3); font-weight: var(--fw-semibold); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.pver { font-size: var(--fs-1); color: var(--text-3); font-variant-numeric: tabular-nums; flex-shrink: 0; }
.ptag {
  flex-shrink: 0;
  padding: 3px 7px;
  border-radius: 999px;
  font-size: var(--fs-1);
  font-weight: var(--fw-semibold);
  line-height: 1;
  white-space: nowrap;
}
.ptag.builtin { background: var(--fill-2); color: var(--text-3); }
.ptag.store { background: var(--accent-soft); color: var(--accent-strong); }
.ptag.accent { background: var(--accent-soft-2); color: var(--accent-strong); }
.ptag.ok { background: var(--fill-2); color: var(--ok-text); }
.ptag.danger { background: var(--danger-soft); color: var(--danger); }

.pdesc {
  font-size: var(--fs-2);
  line-height: 1.45;
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pby { display: flex; align-items: center; gap: 8px; font-size: var(--fs-1); color: var(--text-3); min-width: 0; }
.pby a { color: var(--accent); text-decoration: none; }
.pby a:hover { text-decoration: underline; }
.perr-line { font-size: var(--fs-1); color: var(--danger); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.pact { flex-shrink: 0; display: flex; align-items: center; gap: 6px; }
/* 「打开」专属页入口：hover 文字与箭头转强调色 */
.open-btn { color: var(--text-2); }
.open-btn:hover { color: var(--accent); background: var(--accent-soft); border-color: transparent; }
.open-ic { width: 13px; height: 13px; }
/* 开关按钮：role="switch" + aria-checked；关=fill-2 中性、开=accent 淡底 */
.switch {
  height: 28px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid transparent;
  background: var(--fill-2);
  color: var(--text-2);
  font-size: var(--fs-1);
  font-weight: var(--fw-medium);
  box-shadow: none;
}
.switch:hover { background: var(--fill-3); border-color: transparent; color: var(--text-1); }
.switch.on {
  background: var(--accent-soft);
  color: var(--accent-strong);
}
.switch.on:hover { background: var(--accent-soft-2); border-color: transparent; color: var(--accent-strong); }
.perr { font-size: var(--fs-1); font-weight: var(--fw-medium); color: var(--danger); }
.uninstall-btn { color: var(--text-2); }
.uninstall-btn:hover { color: var(--danger); background: var(--danger-soft); border-color: transparent; }

/* ---- 商店工具栏 ---- */
.store-bar { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
.search { flex: 1; min-width: 0; position: relative; display: flex; align-items: center; }
.search-ic {
  position: absolute;
  left: 10px;
  width: 15px;
  height: 15px;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
  pointer-events: none;
}
.search input {
  width: 100%;
  height: 34px;
  padding: 0 10px 0 32px;
  font-size: var(--fs-2);
  border-radius: var(--radius-m);
}
.store-bar button { height: 34px; padding: 0 12px; flex-shrink: 0; }

.store-source {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  margin: 0 2px 12px;
  font-size: var(--fs-1);
  line-height: 1.5;
  color: var(--text-3);
}
.store-source a { color: var(--accent); text-decoration: none; }
.store-source a:hover { text-decoration: underline; }
.source-cur { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%; }

/* 刷新失败警告条（§5.3：--fill-2 底 + --warn-text 文字） */
.store-warn {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  padding: 8px 12px;
  margin-bottom: 10px;
  border-radius: var(--radius-m);
  background: var(--fill-2);
  color: var(--warn-text);
  font-size: var(--fs-2);
  line-height: 1.45;
}
.store-warn button { height: 28px; padding: 0 10px; color: var(--warn-text); }

/* ---- 商店加载 / 错误状态（§5.1 dashed 卡令牌化）---- */
.store-state {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 22px 18px;
  border: 1px dashed var(--separator-strong);
  border-radius: var(--radius-l);
  background: var(--surface-2);
  color: var(--text-2);
  font-size: var(--fs-2);
}
.store-state.err { border-style: solid; border-color: var(--danger-soft); background: var(--surface); }
.spinner {
  width: 16px;
  height: 16px;
  flex-shrink: 0;
  border-radius: 50%;
  border: 2px solid var(--accent-soft);
  border-top-color: var(--accent);
  animation: pc-spin 0.7s linear infinite;
}
@keyframes pc-spin { to { transform: rotate(360deg); } }
.state-icon {
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  border-radius: var(--radius-m);
  display: grid;
  place-items: center;
  background: var(--danger-soft);
  color: var(--danger);
  font-weight: var(--fw-semibold);
  font-size: var(--fs-4);
}
.state-text { flex: 1; min-width: 0; }
.state-title { font-size: var(--fs-3); font-weight: var(--fw-medium); color: var(--text-2); }
.state-sub { margin-top: 3px; font-size: var(--fs-2); line-height: 1.5; color: var(--text-3); word-break: break-word; }
.state-actions { display: flex; align-items: center; gap: 6px; flex-shrink: 0; }
.state-actions button { height: 32px; padding: 0 12px; }

/* ---- 商店卡片（桌面两列，≤768 单列；默认 --surface 面板，悬停 --shadow-1 微升）---- */
.store-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}
.card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  padding: 14px 14px 12px;
  border: 1px solid var(--separator);
  border-radius: var(--radius-l);
  background: var(--surface);
  transition: box-shadow var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease);
}
.card:hover { border-color: var(--separator); box-shadow: var(--shadow-1); }
.card-head { display: flex; align-items: center; gap: 10px; min-width: 0; }
.card-head .picon { width: 34px; height: 34px; border-radius: var(--radius-m); }
.card-head .picon svg { width: 18px; height: 18px; }
.card-title { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 6px; }
.card-title .pname { font-size: var(--fs-3); }
.card-desc {
  font-size: var(--fs-2);
  line-height: 1.55;
  color: var(--text-2);
  min-height: 37px;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  word-break: break-word;
}
.card-tags { display: flex; flex-wrap: wrap; gap: 4px; }
.tag {
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--fill-2);
  color: var(--text-3);
  font-size: var(--fs-1);
  line-height: 1.4;
}
.card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: auto;
  padding-top: 2px;
}
.card-author { font-size: var(--fs-1); color: var(--text-3); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.card-act { flex-shrink: 0; display: flex; align-items: center; gap: 6px; }
.card-act button { height: 30px; min-width: 62px; padding: 0 12px; justify-content: center; }
.card-err {
  margin: 0;
  padding: 6px 9px;
  border-radius: var(--radius-s);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-1);
  line-height: 1.45;
  word-break: break-word;
}

/* ---- 空态（§5.1：dashed --separator-strong + --surface-2 底）---- */
.empty {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 22px 18px;
  border: 1px dashed var(--separator-strong);
  border-radius: var(--radius-l);
  background: var(--surface-2);
  color: var(--text-3);
}
.empty-icon {
  width: 40px;
  height: 40px;
  flex-shrink: 0;
  border-radius: var(--radius-l);
  display: grid;
  place-items: center;
  background: var(--bg-3);
  border: 1px solid var(--separator);
}
.empty-icon svg {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.empty-title { font-size: var(--fs-3); font-weight: var(--fw-medium); color: var(--text-2); }
.empty-sub { margin-top: 3px; font-size: var(--fs-2); color: var(--text-3); }

/* ---- 弹窗（§4.5/§6.2：--surface 载体 + --shadow-window + 遮罩浅 .32 / 深 .5，220ms fade+4px）---- */
.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 50;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(0, 0, 0, 0.32);
  animation: pc-modal-fade var(--dur-2) var(--ease);
}
@media (prefers-color-scheme: dark) {
  .modal-backdrop { background: rgba(0, 0, 0, 0.5); }
}
.modal {
  width: min(440px, 100%);
  max-height: min(78vh, 640px);
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-xl);
  background: var(--surface);
  border: 1px solid var(--separator);
  box-shadow: var(--shadow-window);
  color: var(--text-1);
  animation: pc-modal-in var(--dur-2) var(--ease);
}
.modal.modal-sm { width: min(400px, 100%); }
.modal-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 14px 6px 18px;
}
.modal-title { margin: 0; font-size: var(--fs-5); font-weight: var(--fw-semibold); }
.modal-x { width: 28px; height: 28px; padding: 0; justify-content: center; border-radius: var(--radius-s); }
.modal-x .icon { width: 15px; height: 15px; }
.modal-body {
  padding: 8px 18px 16px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-height: 0;
  overflow: auto;
}
.field-label { font-size: var(--fs-2); color: var(--text-3); }
.field-input {
  width: 100%;
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-m);
  font-size: var(--fs-2);
}
.modal-text { margin: 0; font-size: var(--fs-3); line-height: 1.6; word-break: break-word; }
.modal-sub { margin: 0; font-size: var(--fs-2); line-height: 1.55; color: var(--text-3); word-break: break-word; }
.modal-sub code {
  padding: 1px 4px;
  border-radius: 4px;
  background: var(--fill-2);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: var(--fs-1);
  color: var(--text-2);
}
.modal-error {
  margin: 0;
  padding: 7px 10px;
  border-radius: var(--radius-s);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-2);
  line-height: 1.5;
}
.modal-foot { display: flex; justify-content: flex-end; gap: 8px; padding: 0 18px 16px; flex-wrap: wrap; }
.modal-foot button { height: 34px; padding: 0 14px; border-radius: var(--radius-s); font-size: var(--fs-3); }
button.danger-solid { background: var(--danger); color: #fff; border-color: transparent; }
button.danger-solid:hover { background: var(--danger-strong); border-color: transparent; }
@keyframes pc-modal-fade { from { opacity: 0; } to { opacity: 1; } }
@keyframes pc-modal-in { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: none; } }

@media (max-width: 768px) {
  .store-grid { grid-template-columns: 1fr; }
  .card-desc { min-height: 0; }
}

@media (max-width: 640px) {
  .prow { padding: 12px 12px; gap: 10px; }
  .pdesc { white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
  .store-bar { flex-wrap: wrap; }
  .search { flex: 1 1 100%; }
  .state-actions { width: 100%; }
  .modal-backdrop { padding: 12px; align-items: flex-end; }
  .modal, .modal.modal-sm { width: 100%; max-height: 82vh; }
}

@media (pointer: coarse) {
  .switch { height: 36px; }
  .pact button { min-height: 36px; }
  .tab { height: 32px; }
  .tabs { padding: 3px; }
  .card-act button { height: 36px; }
  .store-bar button, .store-bar input { height: 40px; }
  .modal-foot button { height: 44px; }
}

@media (prefers-reduced-motion: reduce) {
  .spinner { animation: none; }
  .modal-backdrop, .modal { animation: none; }
}
</style>
