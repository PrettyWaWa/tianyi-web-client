<template>
  <div v-if="!ready" class="boot">
    <div class="boot-card glass">{{ auth.message || '正在连接…' }}</div>
  </div>

  <!-- 未登录：只停留在登录界面，不展示任何示例/模拟数据，也不请求文件/容量 -->
  <LoginView v-else-if="!auth.logged_in" :auth="auth" @refresh="loadAuth" />

  <div v-else class="shell glass">
    <AppSidebar
      :view="view"
      :collapsed="collapsed"
      :expanded="sideExpanded"
      :mobile-open="mobileNav"
      @navigate="navigate"
      @toggle-collapse="collapsed = !collapsed"
      @close-mobile="closeMobileNav(true)"
      @open-capacity="openCapacityFrom"
    />

    <!-- 覆盖层遮罩：不盖 header，保证再点开关可关 -->
    <div v-if="mobileNav" class="nav-scrim" aria-hidden="true" @click="closeMobileNav(false)"></div>

    <div class="main-col">
      <!-- 52px 工具栏：透明融入壳层；左=标题/面包屑/域切换，右=视图注册动作+插件动作+容量胶囊+抽屉钮 -->
      <header class="top">
        <div class="top-left">
          <button
            v-if="isNarrow"
            ref="navToggleEl"
            type="button"
            class="icon-btn ghost nav-toggle"
            aria-label="打开导航"
            title="导航"
            aria-controls="side-nav"
            :aria-expanded="mobileNav"
            @click="toggleMobileNav"
          >
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 6h16M4 12h16M4 18h16" />
            </svg>
          </button>

          <template v-if="tbConfig">
            <template v-for="(item, idx) in tbConfig.left" :key="`tb-l-${idx}`">
              <!-- 视图标题（注册了 title item 的视图用它替代默认标题） -->
              <h1 v-if="item.type === 'title'" class="view-title">{{ resolveText(item.title) }}</h1>

              <!-- 分段控件：tablist（域切换，roving tabindex）或 group（视图切换，aria-pressed） -->
              <div
                v-else-if="item.type === 'seg'"
                class="tb-seg"
                :class="{ 'tb-extra': item.extra }"
                :role="item.press ? 'group' : 'tablist'"
                :aria-label="item.ariaLabel"
              >
                <button
                  v-for="(o, i) in item.options"
                  :id="item.press ? undefined : `scope-tab-${o.id}`"
                  :key="o.id"
                  type="button"
                  class="tb-seg-tab"
                  :class="{ on: item.current() === o.id }"
                  :role="item.press ? undefined : 'tab'"
                  :aria-selected="item.press ? undefined : item.current() === o.id"
                  :aria-pressed="item.press ? item.current() === o.id : undefined"
                  :aria-controls="item.press ? undefined : 'file-panel'"
                  :aria-label="o.ariaLabel || (o.text ? undefined : o.label)"
                  :title="o.ariaLabel || o.label"
                  :tabindex="item.press || item.current() === o.id ? 0 : -1"
                  @click="item.onSelect(o.id)"
                  @keydown="item.onTabKey ? item.onTabKey($event, i) : undefined"
                >
                  <svg v-if="o.icon" class="icon" viewBox="0 0 24 24" aria-hidden="true">
                    <path v-for="(d, j) in o.icon" :key="j" :d="d" />
                  </svg>
                  <span v-if="o.text">{{ o.text }}</span>
                </button>
              </div>

              <!-- 面包屑（当前段 590 text-1，可点上级 text-2，chevron 12px） -->
              <nav v-else-if="item.type === 'crumbs'" class="tb-crumbs" aria-label="当前位置">
                <template v-for="(c, ci) in item.items()" :key="c.key">
                  <svg v-if="ci > 0" class="tb-chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                  <span v-if="c.ellipsis" class="tb-crumb-ellipsis" :title="c.title" aria-hidden="true">…</span>
                  <button
                    v-else
                    type="button"
                    class="tb-crumb"
                    :class="{ current: c.current }"
                    :aria-current="c.current ? 'page' : undefined"
                    @click="item.onGo(c.index)"
                  >{{ c.name }}</button>
                </template>
              </nav>
            </template>

            <!-- 面包屑替代标题时保留语义 h1（视觉隐藏） -->
            <h1 v-if="!tbHasTitle" class="view-title sr-only">{{ currentTitle }}</h1>
          </template>
          <h1 v-else class="view-title">{{ currentTitle }}</h1>

          <span v-if="headerMeta.sub" class="view-sub">· {{ headerMeta.sub }}</span>
        </div>

        <div class="top-spacer"></div>

        <div class="top-right">
          <!-- 当前视图注册的工具栏动作（按钮 / 分段控件；seg 渲染结构与左侧一致） -->
          <template v-for="(a, idx) in tbActions" :key="`tb-r-${idx}-${a.id || a.type}`">
            <button
              v-if="a.type === 'button'"
              type="button"
              :class="tbActionClass(a)"
              :disabled="a.disabled ? !!a.disabled() : false"
              :aria-label="a.iconOnly ? a.label : undefined"
              :title="a.label"
              @click="runToolbarAction(a)"
            >
              <svg class="icon" :class="{ spin: a.spinning ? !!a.spinning() : false }" viewBox="0 0 24 24" aria-hidden="true">
                <path v-for="(d, j) in a.icon || []" :key="j" :d="d" />
              </svg>
              <span v-if="!a.iconOnly" class="act-text">{{ a.label }}</span>
            </button>

            <!-- 分段控件（如文件页「列表|网格」）：press → group+aria-pressed；tablist → roving tabindex -->
            <div
              v-else-if="a.type === 'seg'"
              class="tb-seg"
              :class="{ 'tb-extra': a.extra }"
              :role="a.press ? 'group' : 'tablist'"
              :aria-label="a.ariaLabel"
            >
              <button
                v-for="(o, i) in a.options"
                :id="a.press ? undefined : `scope-tab-${o.id}`"
                :key="o.id"
                type="button"
                class="tb-seg-tab"
                :class="{ on: a.current() === o.id }"
                :role="a.press ? undefined : 'tab'"
                :aria-selected="a.press ? undefined : a.current() === o.id"
                :aria-pressed="a.press ? a.current() === o.id : undefined"
                :aria-controls="a.press ? undefined : 'file-panel'"
                :aria-label="o.ariaLabel || (o.text ? undefined : o.label)"
                :title="o.ariaLabel || o.label"
                :tabindex="a.press || a.current() === o.id ? 0 : -1"
                @click="a.onSelect(o.id)"
                @keydown="a.onTabKey ? a.onTabKey($event, i) : undefined"
              >
                <svg v-if="o.icon" class="icon" viewBox="0 0 24 24" aria-hidden="true">
                  <path v-for="(d, j) in o.icon" :key="j" :d="d" />
                </svg>
                <span v-if="o.text">{{ o.text }}</span>
              </button>
            </div>
          </template>

          <!-- 插件注册的 header 动作（沿用现有机制） -->
          <button
            v-for="a in headerActions"
            :key="a.pluginId + ':' + a.id"
            type="button"
            :class="(a.icon.length ? 'icon-btn ghost' : 'ghost sm') + ' tb-act'"
            :aria-label="a.label"
            :title="a.label"
            @click="runHeaderAction(a)"
          >
            <svg v-if="a.icon.length" class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path v-for="(d, i) in a.icon" :key="i" :d="d" />
            </svg>
            <span v-else class="act-text">{{ a.label }}</span>
          </button>

          <!-- 侧栏处于「≥1024 且展开」时不显示，避免与存储卡重复 -->
          <CapacityPill v-if="showPill" @open="openCapacityFrom" />

          <button
            type="button"
            class="icon-btn ghost"
            aria-label="容量详情面板"
            title="容量详情"
            aria-controls="app-drawer"
            :aria-expanded="drawerOpen"
            @click="toggleDrawer"
          >
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 5.5h16v13H4zM15 5.5v13" />
            </svg>
          </button>
        </div>
      </header>

      <div class="view-host">
        <component
          :is="currentComponent"
          v-bind="viewProps"
          @refresh="loadAuth"
          @close="closeDrawerAndRestore"
        />
      </div>
    </div>

    <div v-if="drawerOpen && !isWide" class="scrim" aria-hidden="true" @click="closeDrawerAndRestore"></div>

    <aside
      v-if="drawerOpen && activePanel"
      id="app-drawer"
      class="drawer"
      :class="{ docked: isWide }"
      :role="isWide ? 'complementary' : 'dialog'"
      :aria-modal="isWide ? undefined : 'true'"
      :aria-label="activePanel.title"
    >
      <component :is="activePanel.component" @close="closeDrawerAndRestore" />
    </aside>
  </div>

  <UploadTray />
  <AppToast />
</template>

<script setup>
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue'
import { api } from './api'
import FilesView from './views/FilesView.vue'
import LoginView from './views/LoginView.vue'
import SettingsView from './views/SettingsView.vue'
import PluginCenterView from './views/PluginCenterView.vue'
import AppSidebar from './components/AppSidebar.vue'
import AppToast from './components/AppToast.vue'
import UploadTray from './components/UploadTray.vue'
import CapacityPill from './components/CapacityPill.vue'
import {
  views as pluginViews,
  drawerPanels,
  headerActions,
  drawer as drawerState,
  openDrawer,
  closeDrawer
} from './plugins/registry'
import { ensureCapacity, resetCapacity } from './store/capacity'
import { resetUploadQueue } from './store/upload'
import { clearToasts, toast as pushToast } from './store/toast'
import { clearToolbar, headerMeta, popEscTop, runEscFallback, setHeaderSub, toolbarState } from './store/shell'

// 内置插件与本地已安装的商店插件已在 main.js 挂载前完成注册（幂等，此处不再重复调用）

const CORE_COMPONENTS = {
  files: markRaw(FilesView),
  settings: markRaw(SettingsView),
  plugins: markRaw(PluginCenterView)
}
const CORE_TITLES = { files: '文件', settings: '设置', plugins: '插件中心' }

// 折叠态持久化：ty.sidebar.collapsed（'1'=折叠）；App 持有状态（sideExpanded/showPill 依赖），在此读写
const SIDEBAR_COLLAPSED_KEY = 'ty.sidebar.collapsed'
function readSidebarCollapsed() {
  try {
    return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === '1'
  } catch {
    return false
  }
}
const collapsed = ref(readSidebarCollapsed())
watch(collapsed, (v) => {
  try {
    localStorage.setItem(SIDEBAR_COLLAPSED_KEY, v ? '1' : '0')
  } catch {
    /* 忽略隐私模式写入失败 */
  }
})

const mobileNav = ref(false)
const isNarrow = ref(false)   // <1024：侧栏/抽屉走覆盖层，header 出导航开关
const isWide = ref(false)     // >=1280：抽屉并列停靠
// 告知面板组件处于并列停靠态（由 shell 的抽屉开关承担关闭，面板不再重复渲染关闭按钮）
provide('drawerDocked', isWide)
const ready = ref(false)
const lastTrigger = ref(null)
const navToggleEl = ref(null)

const auth = ref({
  logged_in: false,
  driver: '',
  message: '',
  driver_name: '',
  driver_transport: '',
  backend_url: '',
  login_storage: ''
})

const validKeys = computed(() => [...Object.keys(CORE_COMPONENTS), ...Object.keys(pluginViews)])
const view = ref(validKeys.value.includes(location.hash.slice(1)) ? location.hash.slice(1) : 'files')

const currentComponent = computed(
  () => CORE_COMPONENTS[view.value] || pluginViews[view.value]?.component || CORE_COMPONENTS.files
)
const currentTitle = computed(
  () => CORE_TITLES[view.value] || pluginViews[view.value]?.title || CORE_TITLES.files
)
const viewProps = computed(() => (view.value === 'files' || view.value === 'settings' ? { auth: auth.value } : {}))

// ---------- 工具栏注册渲染 ----------
const tbConfig = computed(() => toolbarState.config)
const tbHasTitle = computed(() => !!(tbConfig.value?.left || []).some((i) => i.type === 'title'))
const tbActions = computed(() =>
  (tbConfig.value?.right || []).filter((i) => i.type === 'button' || i.type === 'seg')
)

function resolveText(v) {
  return typeof v === 'function' ? v() : v
}

function tbActionClass(a) {
  const size = a.iconOnly ? 'icon-btn' : 'sm'
  const tone = a.primary ? 'primary' : 'ghost'
  const extra = a.extra ? ' tb-extra' : ''
  return `tb-act ${size} ${tone}${extra}`
}

function runToolbarAction(a) {
  try {
    a.run()
  } catch (e) {
    pushToast(e?.message ? `操作失败：${e.message}` : '操作失败', 'danger')
  }
}

// ≤1023 侧栏是覆盖式导航，始终展示完整标签；≥1024 受 collapsed 控制
const sideExpanded = computed(() => !collapsed.value || isNarrow.value)
// 容量胶囊：侧栏不在「≥1024 且展开」内联态时显示（收起显示、<1024 常显、展开隐藏）
const showPill = computed(() => collapsed.value || isNarrow.value)

const activePanel = computed(() => (drawerState.panelId ? drawerPanels[drawerState.panelId] || null : null))
const drawerOpen = computed(() => drawerState.open && !!activePanel.value)

async function loadAuth() {
  try {
    auth.value = await api.authStatus()
  } catch (e) {
    auth.value = {
      ...auth.value,
      logged_in: false,
      message: e?.message ? `无法连接后端服务：${e.message}` : '无法连接后端服务'
    }
  } finally {
    ready.value = true
  }
}

function navigate(key) {
  mobileNav.value = false
  if (validKeys.value.includes(key)) view.value = key
}

function onHashChange() {
  const key = location.hash.slice(1)
  if (validKeys.value.includes(key)) {
    if (key !== view.value) view.value = key
    return
  }
  if (key !== 'files') history.replaceState(null, '', '#files')
  if (view.value !== 'files') view.value = 'files'
}

function syncViewport() {
  const w = window.innerWidth
  isNarrow.value = w < 1024
  isWide.value = w >= 1280
}

// ---------- 覆盖层互斥 ----------
function closeMobileNav(restoreFocus) {
  if (!mobileNav.value) return
  mobileNav.value = false
  if (restoreFocus) nextTick(() => navToggleEl.value?.focus?.())
}

function toggleMobileNav() {
  if (mobileNav.value) {
    closeMobileNav(true)
    return
  }
  if (drawerState.open) closeDrawer() // 与抽屉互斥
  mobileNav.value = true
}

// ---------- 抽屉 ----------
function openCapacityFrom(ev) {
  lastTrigger.value = (ev && ev.currentTarget) || null
  if (!drawerPanels.capacity) {
    pushToast('容量面板由「存储容量」插件提供，请先在插件中心启用', 'info')
    return
  }
  mobileNav.value = false // 与覆盖式导航互斥
  openDrawer('capacity')
}

function toggleDrawer(ev) {
  if (drawerOpen.value) closeDrawerAndRestore()
  else openCapacityFrom(ev)
}

function closeDrawerAndRestore() {
  const el = lastTrigger.value || navToggleEl.value
  lastTrigger.value = null
  closeDrawer()
  if (!el) return
  nextTick(() => {
    if (typeof el.focus === 'function') el.focus()
  })
}

function runHeaderAction(action) {
  try {
    action.run({ toast: pushToast, openDrawer, closeDrawer, api })
  } catch (e) {
    pushToast(e?.message ? `操作失败：${e.message}` : '操作失败', 'danger')
  }
}

// ---------- Esc：popover → 导航覆盖层/抽屉 → 清除选中 ----------
function onKeydown(e) {
  if (e.key !== 'Escape') return
  const top = popEscTop()
  if (top) {
    e.preventDefault()
    top()
    return
  }
  if (mobileNav.value) {
    closeMobileNav(true)
    return
  }
  if (drawerState.open) {
    closeDrawerAndRestore()
    return
  }
  runEscFallback()
}

watch(
  view,
  (v) => {
    setHeaderSub('')
    clearToolbar() // 视图切换兜底清理工具栏注册（视图自身 onBeforeUnmount 也会注销）
    if (location.hash.slice(1) !== v) history.replaceState(null, '', `#${v}`)
  },
  // 首屏同样规范化 hash：无效 hash（如已移除的 #upload）或空 hash 一律回落 #files
  { immediate: true }
)

// 插件视图被停用 / 视图 key 失效 → 回文件页
watch(validKeys, (keys) => {
  if (!keys.includes(view.value)) view.value = 'files'
})

// 离开窄屏时收起覆盖式导航
watch(isNarrow, (n) => {
  if (!n) mobileNav.value = false
})

// 抽屉被任意入口（含插件 ctx）打开时，关掉覆盖式导航
watch(() => drawerState.open, (open) => {
  if (open) mobileNav.value = false
})

// 登录态：登录后拉一次容量；退出登录清空容量/抽屉/toast，不再请求
watch(
  () => auth.value.logged_in,
  (loggedIn) => {
    if (loggedIn) {
      ensureCapacity()
      return
    }
    resetCapacity()
    resetUploadQueue()
    clearToasts()
    setHeaderSub('')
    clearToolbar()
    drawerState.open = false
    mobileNav.value = false
  },
  { immediate: true }
)

// 面板被插件停用移除时兜底关闭
watch(activePanel, (panel) => {
  if (!panel && drawerState.open) drawerState.open = false
})

// 阻止浏览器在任意位置默认打开被拖入的文件（由文件页自行处理上传）
function hasFileDrag(e) {
  const types = e.dataTransfer?.types
  return !!types && Array.from(types).includes('Files')
}
function blockFileDrop(e) {
  if (hasFileDrag(e)) e.preventDefault()
}

onMounted(() => {
  syncViewport()
  window.addEventListener('resize', syncViewport)
  window.addEventListener('hashchange', onHashChange)
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('dragover', blockFileDrop)
  window.addEventListener('drop', blockFileDrop)
  loadAuth()
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', syncViewport)
  window.removeEventListener('hashchange', onHashChange)
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('dragover', blockFileDrop)
  window.removeEventListener('drop', blockFileDrop)
})
</script>

<style scoped>
.boot { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; padding: 24px; }
.boot-card { padding: 16px 22px; font-size: var(--fs-3); color: var(--text-2); }

.shell {
  position: fixed;
  inset: 14px;
  display: flex;
  overflow: hidden;
  border-radius: var(--radius-2xl);
}

.main-col { flex: 1; min-width: 0; display: flex; flex-direction: column; }

/* header（工具栏）：z 2（与内联侧栏同层），透明底融入壳层 */
.top {
  position: relative;
  z-index: 2;
  height: 52px;
  flex-shrink: 0;
  padding: 0 18px;
  display: flex;
  align-items: center;
  gap: 10px;
  border-bottom: 1px solid var(--separator);
}
.top-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  max-width: 40%;
}
.view-title {
  font-size: var(--fs-4);
  font-weight: var(--fw-semibold);
  color: var(--text-1);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.view-sub {
  flex-shrink: 0;
  font-size: var(--fs-2);
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.top-spacer { flex: 1; }
.top-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
.nav-toggle { display: inline-flex; }

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
  border: 0;
}

/* ---- 分段控件（域切换 tablist / 视图切换 group）：--fill-2 轨道 + --surface 选中滑块 ---- */
.tb-seg {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 28px;
  padding: 2px;
  flex-shrink: 0;
  border-radius: 8px;
  background: var(--fill-2);
}
.tb-seg-tab {
  height: 22px;
  padding: 0 10px;
  border: none;
  border-radius: 6px;
  background: transparent;
  box-shadow: none;
  font-size: var(--fs-2);
  font-weight: var(--fw-medium);
  color: var(--text-2);
  line-height: 1;
  transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease),
    box-shadow var(--dur-1) var(--ease);
}
.tb-seg-tab:hover { background: transparent; color: var(--text-1); }
.tb-seg-tab.on {
  background: var(--surface);
  color: var(--text-1);
  font-weight: var(--fw-semibold);
  box-shadow: var(--shadow-1);
}
.tb-seg-tab.on:hover { background: var(--surface); }
.tb-seg-tab:focus-visible { box-shadow: var(--focus-ring); outline: none; }
.tb-seg-tab .icon { width: 15px; height: 15px; }

/* ---- 面包屑 ---- */
.tb-crumbs {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  min-width: 0;
  min-height: 28px;
  flex-shrink: 1;
}
.tb-crumb {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 100%;
  border: none;
  background: transparent;
  box-shadow: none;
  padding: 2px 4px;
  border-radius: var(--radius-s);
  font-size: var(--fs-3);
  color: var(--text-2);
  line-height: 1.4;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tb-crumb:hover { background: var(--fill-1); color: var(--text-1); }
.tb-crumb.current { color: var(--text-1); font-weight: var(--fw-semibold); cursor: default; }
.tb-crumb.current:hover { background: transparent; }
.tb-crumb:focus-visible { box-shadow: var(--focus-ring); outline: none; }
.tb-crumb-ellipsis { font-size: var(--fs-3); color: var(--text-3); padding: 0 2px; }
.tb-chev {
  width: 12px;
  height: 12px;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
  flex-shrink: 0;
}

/* ---- 工具栏动作：≤1023 去文字只留图标（规范 §3.2 溢出策略） ---- */
.tb-act { flex-shrink: 0; }
@media (max-width: 1023px) {
  .top-right .act-text { display: none; }
  .top-right .tb-act.sm { width: 28px; padding: 0; justify-content: center; }
}
/* ≤640 动作区只留上传/刷新（extra 标记的控件隐藏） */
@media (max-width: 640px) {
  .top-right .tb-extra { display: none; }
}

/* 刷新中图标旋转（§5.4）；reduced-motion 由 global.css 全局降级为静止 */
.spin { animation: tb-spin 0.7s linear infinite; }
@keyframes tb-spin { to { transform: rotate(360deg); } }

.view-host {
  position: relative;
  z-index: 1;
  flex: 1;
  min-height: 0;
  min-width: 0;
  display: flex;
  overflow: hidden;
}

/* 抽屉：z 4（scrim z 3），覆盖态与停靠态底色均由令牌推导 */
.drawer {
  position: absolute;
  top: 52px;
  right: 0;
  bottom: 0;
  width: min(340px, 100%);
  z-index: 4;
  overflow-y: auto;
  /* 覆盖态压在内容之上：--surface 93% 近似不透明，避免透字 */
  background: color-mix(in srgb, var(--surface) 93%, transparent);
  backdrop-filter: blur(24px) saturate(1.4);
  -webkit-backdrop-filter: blur(24px) saturate(1.4);
  border-left: 1px solid var(--separator);
  animation: drawer-in var(--dur-3) var(--ease);
}

/* scrim：z 3，中性遮罩 */
.scrim,
.nav-scrim {
  position: absolute;
  inset: 52px 0 0 0;
  z-index: 3;
  background: rgba(0, 0, 0, 0.28);
  animation: scrim-in var(--dur-1) linear;
}

@keyframes drawer-in {
  from { opacity: 0; transform: translateX(12px); }
  to { opacity: 1; transform: translateX(0); }
}
@keyframes scrim-in {
  from { opacity: 0; }
  to { opacity: 1; }
}

@media (min-width: 1280px) {
  .drawer.docked {
    position: relative;
    inset: auto;
    width: 360px;
    flex-shrink: 0;
    z-index: auto;
    background: color-mix(in srgb, var(--surface-2) 55%, transparent);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    animation: none;
  }
}

@media (max-width: 768px) {
  .view-sub { display: none; }
  .top { padding: 0 12px; gap: 8px; }
}

@media (max-width: 640px) {
  .shell { inset: 8px; border-radius: 18px; }
  .top { padding: 0 12px; }
  /* 相对 .shell 的 100%，抽屉左缘与 shell 对齐，不因 100vw 超出被裁切 */
  .drawer { width: 100%; }
}

@media (pointer: coarse) {
  .top-right { gap: 6px; }
  .tb-seg { height: 36px; }
  .tb-seg-tab { height: 30px; padding: 0 12px; }
}

@media (prefers-reduced-motion: reduce) {
  .drawer,
  .scrim,
  .nav-scrim { animation: none; }
  .spin { animation: none; }
}
</style>
