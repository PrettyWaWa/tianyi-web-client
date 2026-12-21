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

    <div v-if="open" class="menu" role="menu" :aria-label="label">
      <button
        v-for="a in actions"
        :key="a.pluginId + ':' + a.id"
        type="button"
        role="menuitem"
        class="menu-item"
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
const rootEl = ref(null)
let offEsc = null

function onDocDown(e) {
  if (!open.value) return
  if (rootEl.value && rootEl.value.contains(e.target)) return
  close()
}

function openMenu() {
  if (open.value || !props.actions.length) return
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
.menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + 6px);
  z-index: 5;
  min-width: 148px;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  border-radius: 12px;
  background: #fff;
  border: 1px solid var(--line);
  box-shadow: 0 10px 30px rgba(24, 44, 84, 0.16);
  animation: menu-in var(--dur-1, 150ms) cubic-bezier(0.4, 0, 0.2, 1);
}
.menu-item {
  justify-content: flex-start;
  width: 100%;
  min-height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: 8px;
  background: transparent;
  box-shadow: none;
  font-size: 12.5px;
  color: var(--ink);
}
.menu-item:hover { background: var(--accent-soft); color: var(--accent-strong); border-color: transparent; }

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
