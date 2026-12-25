<template>
  <div ref="rootEl" class="more">
    <button
      type="button"
      class="ghost sm more-btn"
      aria-haspopup="menu"
      :aria-expanded="open"
      :aria-label="label"
      @click.stop="toggle"
    >{{ label }}</button>

    <div v-if="open" ref="menuEl" class="menu" :class="{ down }" role="menu" :aria-label="label">
      <button
        v-for="a in actions"
        :key="a.key || (a.pluginId + ':' + a.id)"
        type="button"
        role="menuitem"
        class="menu-item"
        :class="{ danger: a.danger }"
        @click="pick(a)"
      >{{ a.label }}</button>
    </div>
  </div>
</template>

<script setup>
import { onBeforeUnmount, ref, watch } from 'vue'
import { pushEsc } from '../store/shell'

const props = defineProps({
  label: { type: String, default: '更多' },
  actions: { type: Array, default: () => [] }
})
const emit = defineEmits(['run'])

const open = ref(false)
const down = ref(false)
const rootEl = ref(null)
const menuEl = ref(null)
let offEsc = null

// 预估菜单高度：用于判断向上弹出是否会被视口顶部裁掉
function estimateHeight() {
  const coarse = typeof window !== 'undefined' && window.matchMedia
    && window.matchMedia('(pointer: coarse)').matches
  const item = coarse ? 46 : 32
  return props.actions.length * item + 14
}

function onDocDown(e) {
  if (!open.value) return
  if (rootEl.value && rootEl.value.contains(e.target)) return
  close()
}

function openMenu() {
  if (open.value || !props.actions.length) return
  // 默认向上弹出（适配底部浮动条）；上方空间不足时改为向下，避免被视口裁切
  if (rootEl.value) {
    const rect = rootEl.value.getBoundingClientRect()
    const above = rect.top - 8
    const below = window.innerHeight - rect.bottom - 8
    const need = estimateHeight()
    down.value = above < need && below > above
  }
  open.value = true
  document.addEventListener('mousedown', onDocDown, true)
  offEsc = pushEsc(() => close())
}

function close() {
  if (!open.value) return
  open.value = false
  document.removeEventListener('mousedown', onDocDown, true)
  if (offEsc) { offEsc(); offEsc = null }
}

function toggle() {
  if (open.value) close()
  else openMenu()
}

function pick(a) {
  close()
  emit('run', a)
}

watch(() => props.actions.length, (n) => { if (!n) close() })

onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocDown, true)
  if (offEsc) offEsc()
})
</script>

<style scoped>
.more { position: relative; display: inline-flex; }
/* 菜单体：z 5（页内浮层，规范 §6.1）；.glass 材质 blur 20px */
.menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + 6px);
  z-index: 5;
  min-width: 180px;
  padding: 5px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  border-radius: var(--radius-m);
  background: var(--glass-bg);
  border: 1px solid var(--glass-brd);
  backdrop-filter: blur(20px) saturate(1.2);
  -webkit-backdrop-filter: blur(20px) saturate(1.2);
  box-shadow: var(--shadow-window);
  animation: menu-in var(--dur-1) var(--ease);
}
.menu.down {
  top: calc(100% + 6px);
  bottom: auto;
}
.menu-item {
  justify-content: flex-start;
  width: 100%;
  min-height: 30px;
  padding: 0 10px;
  border: none;
  border-radius: var(--radius-s);
  background: transparent;
  box-shadow: none;
  font-size: var(--fs-3);
  color: var(--text-1);
}
/* macOS 菜单选中语义：accent 填充白字 */
.menu-item:hover { background: var(--accent); color: #fff; border-color: transparent; }
.menu-item.danger { color: var(--danger); }
.menu-item.danger:hover { background: var(--danger); color: #fff; }

@keyframes menu-in {
  from { opacity: 0; transform: translateY(6px); }
  to { opacity: 1; transform: translateY(0); }
}

@media (pointer: coarse) {
  .menu-item { min-height: 44px; }
}

@media (prefers-reduced-motion: reduce) {
  .menu { animation: none; }
}
</style>
