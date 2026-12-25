<template>
  <aside id="side-nav" class="side" :class="{ expanded, 'mobile-open': mobileOpen }">
    <div class="side-top">
      <div class="brand" title="天翼云盘 · 网页客户端">
        <span class="mark" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="M7.2 18a4.3 4.3 0 0 1-.5-8.57A5.8 5.8 0 0 1 18 10.2a4 4 0 0 1 0 7.8H7.2Z" /></svg>
        </span>
        <span v-if="expanded" class="brand-text">
          <b>天翼云盘</b>
          <small>网页客户端</small>
        </span>
      </div>

      <!-- ≥1024：展开/收起内联侧栏（折叠态持久化 ty.sidebar.collapsed，由壳层写入） -->
      <button
        type="button"
        class="collapse ghost"
        :title="collapsed ? '展开侧栏' : '收起侧栏'"
        :aria-label="collapsed ? '展开侧栏' : '收起侧栏'"
        aria-controls="side-nav"
        :aria-expanded="!collapsed"
        @click="emit('toggle-collapse')"
      >
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
          <path d="M4 5.5h16v13H4zM9.5 5.5v13" />
        </svg>
      </button>

      <!-- ≤1023：关闭覆盖式导航 -->
      <button
        type="button"
        class="collapse ghost close-mobile"
        aria-label="关闭导航"
        title="关闭导航"
        aria-controls="side-nav"
        @click="emit('close-mobile')"
      >
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
          <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" />
        </svg>
      </button>
    </div>

    <nav class="nav" aria-label="主导航">
      <h2 class="group-title">收藏</h2>

      <button
        v-for="v in CORE_NAV"
        :key="v.key"
        type="button"
        class="nav-item"
        :class="{ active: view === v.key }"
        :aria-current="view === v.key ? 'page' : undefined"
        :title="expanded ? undefined : v.label"
        :aria-label="expanded ? undefined : v.label"
        @click="emit('navigate', v.key)"
      >
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
          <path v-for="(d, i) in v.icon" :key="i" :d="d" />
        </svg>
        <span v-if="expanded" class="nav-label">{{ v.label }}</span>
      </button>

      <h2 class="group-title">插件</h2>

      <!-- 扩展组首项固定「插件中心」（系统项，不可禁用），其后为插件动态注册项 -->
      <button
        type="button"
        class="nav-item"
        :class="{ active: view === EXT_HEAD.key }"
        :aria-current="view === EXT_HEAD.key ? 'page' : undefined"
        :title="expanded ? undefined : EXT_HEAD.label"
        :aria-label="expanded ? undefined : EXT_HEAD.label"
        @click="emit('navigate', EXT_HEAD.key)"
      >
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
          <path v-for="(d, i) in EXT_HEAD.icon" :key="i" :d="d" />
        </svg>
        <span v-if="expanded" class="nav-label">{{ EXT_HEAD.label }}</span>
      </button>

      <button
        v-for="n in extensionNav"
        :key="n.pluginId + ':' + n.key"
        type="button"
        class="nav-item"
        :class="{ active: view === n.key }"
        :aria-current="view === n.key ? 'page' : undefined"
        :title="expanded ? undefined : n.label"
        :aria-label="expanded ? undefined : n.label"
        @click="emit('navigate', n.key)"
      >
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
          <path v-for="(d, i) in n.icon" :key="i" :d="d" />
        </svg>
        <span v-if="expanded" class="nav-label">{{ n.label }}</span>
      </button>
    </nav>

    <div class="side-foot">
      <div class="conn" :title="connected ? '已连接' : '未连接'">
        <span class="dot" :class="{ off: !connected }"></span>
        <span v-if="expanded" class="conn-text">已连接</span>
      </div>

      <div v-if="expanded" class="cap-area">
        <CapacityCard @open="onOpenCapacity" />
      </div>
      <div v-else class="cap-area ring-area">
        <CapacityRing @open="onOpenCapacity" />
      </div>
    </div>
  </aside>
</template>

<script setup>
import { extensionNav } from '../plugins/registry'
import CapacityCard from './CapacityCard.vue'
import CapacityRing from './CapacityRing.vue'

defineProps({
  view: { type: String, default: 'files' },
  collapsed: { type: Boolean, default: true },
  expanded: { type: Boolean, default: false },
  mobileOpen: { type: Boolean, default: false },
  connected: { type: Boolean, default: true }
})

const emit = defineEmits(['navigate', 'toggle-collapse', 'close-mobile', 'open-capacity'])

// 「收藏」组：文件 / 设置
const CORE_NAV = [
  {
    key: 'files',
    label: '文件',
    icon: ['M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z']
  },
  {
    key: 'settings',
    label: '设置',
    icon: ['M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.5-2-3.4-2.3 1a7.4 7.4 0 0 0-2-1.2L14.6 3h-4l-.4 2.7a7.4 7.4 0 0 0-2 1.2l-2.3-1-2 3.4 2 1.5a7.4 7.4 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-1a7.4 7.4 0 0 0 2 1.2l.4 2.7h4l.4-2.7a7.4 7.4 0 0 0 2-1.2l2.3 1 2-3.4-2-1.5c.1-.4.1-.8.1-1.2Z']
  }
]

// 「插件」组首项：插件中心（拼图线性 icon）
const EXT_HEAD = {
  key: 'plugins',
  label: '插件中心',
  icon: ['M10 4.5a1.5 1.5 0 0 1 3 0V6h2.5A1.5 1.5 0 0 1 17 7.5V10h1.5a1.5 1.5 0 0 1 0 3H17v2.5a1.5 1.5 0 0 1-1.5 1.5H13v-1.5a1.5 1.5 0 0 0-3 0V17H7.5A1.5 1.5 0 0 1 6 15.5V13H4.5a1.5 1.5 0 0 1 0-3H6V7.5A1.5 1.5 0 0 1 7.5 6H10V4.5Z']
}

function onOpenCapacity(ev) {
  emit('open-capacity', ev)
}
</script>

<style scoped>
.side {
  width: 64px;
  flex-shrink: 0;
  position: relative;
  z-index: 2;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 10px;
  /* 壳层内：只取半透明底色，不叠加 backdrop-filter（禁止玻璃嵌套） */
  background: var(--glass-bg);
  border-right: 1px solid var(--separator);
  transition: width var(--dur-3) var(--ease);
  overflow: hidden;
}
.side.expanded { width: 216px; }

.side-top { display: flex; flex-direction: column; align-items: center; gap: 8px; }
.side.expanded .side-top { flex-direction: row; justify-content: space-between; padding: 0 2px; }

.brand { display: flex; align-items: center; gap: 9px; min-width: 0; }
.mark {
  width: 32px;
  height: 32px;
  flex-shrink: 0;
  border-radius: var(--radius-m);
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  border: 1px solid var(--accent-soft-2);
  color: var(--accent);
}
.mark svg {
  width: 18px;
  height: 18px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.brand-text { display: flex; flex-direction: column; line-height: 1.25; min-width: 0; }
.brand-text b { font-size: var(--fs-3); font-weight: var(--fw-semibold); color: var(--text-1); white-space: nowrap; }
.brand-text small { font-size: var(--fs-1); color: var(--text-3); letter-spacing: 0.06em; white-space: nowrap; }

.collapse { width: 28px; height: 28px; padding: 0; justify-content: center; border-radius: var(--radius-s); flex-shrink: 0; }
.close-mobile { display: none; }

.nav { display: flex; flex-direction: column; gap: 2px; min-height: 0; overflow-y: auto; }

/* 分组标题：--fs-1 500 --text-3（Finder 式分组） */
.group-title {
  margin: 0;
  padding: 14px 10px 4px;
  font-size: var(--fs-1);
  font-weight: var(--fw-medium);
  color: var(--text-3);
  white-space: nowrap;
  overflow: hidden;
}
.side:not(.expanded) .group-title { display: none; }

.nav-item {
  width: 100%;
  height: 32px;
  padding: 0 10px;
  justify-content: flex-start;
  gap: 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-s);
  background: transparent;
  box-shadow: none;
  color: var(--text-1);
  font-size: var(--fs-3);
  font-weight: var(--fw-medium);
}
.nav-item .icon { color: var(--text-2); }
.nav-item:hover { background: var(--fill-1); }
.nav-item:active { background: var(--fill-3); }
.nav-item:focus-visible { box-shadow: var(--focus-ring); outline: none; }
/* 选中：accent 淡底 + accent 文字/图标（禁灰底加粗组合） */
.nav-item.active {
  background: var(--fill-selected);
  color: var(--accent);
  font-weight: var(--fw-semibold);
}
.nav-item.active .icon { color: var(--accent); }
.side:not(.expanded) .nav-item { width: 44px; padding: 0; justify-content: center; }
.nav-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.side-foot { margin-top: auto; display: flex; flex-direction: column; align-items: center; gap: 10px; }
.side.expanded .side-foot { align-items: stretch; }

.conn {
  width: 32px;
  height: 28px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  border-radius: var(--radius-m);
  font-size: var(--fs-2);
  color: var(--text-2);
  white-space: nowrap;
  overflow: hidden;
}
.side.expanded .conn { width: 100%; justify-content: flex-start; padding: 0 10px; }
.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--ok);
  flex-shrink: 0;
}
.dot.off { background: var(--text-3); }

.cap-area { display: flex; justify-content: center; width: 100%; max-width: 192px; }
.cap-area.ring-area { max-width: none; width: 32px; }

/* ≤1023：off-canvas 覆盖式导航（.shell 为 fixed 定位，作为包含块），机制沿用现状 */
@media (max-width: 1023px) {
  .side,
  .side.expanded {
    position: absolute;
    left: 0;
    top: 52px;
    bottom: 0;
    width: min(240px, 82vw);
    z-index: 4;
    padding: 14px 12px;
    border-radius: 0 16px 16px 0;
    border-right: 1px solid var(--separator);
    background: color-mix(in srgb, var(--surface) 93%, transparent);
    backdrop-filter: blur(24px) saturate(1.4);
    -webkit-backdrop-filter: blur(24px) saturate(1.4);
    box-shadow: var(--shadow-window);
    transform: translateX(-100%);
    transition: transform var(--dur-3) var(--ease);
  }
  .side.mobile-open { transform: translateX(0); }
  .side .collapse { display: none; }
  .side .close-mobile { display: inline-flex; }
  .side .side-top { flex-direction: row; justify-content: space-between; padding: 0 2px; }
  .side .nav-item { width: 100%; padding: 0 10px; justify-content: flex-start; }
}

@media (pointer: coarse) {
  .nav-item { height: 44px; }
  .collapse { width: 44px; height: 44px; }
  .conn { height: 32px; }
  .cap-area.ring-area { width: 44px; }
}

@media (prefers-reduced-motion: reduce) {
  .side,
  .side.expanded { transition: none; }
}
</style>
