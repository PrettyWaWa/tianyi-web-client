<template>
  <button
    type="button"
    class="cap-card"
    :aria-label="`${sentence}，查看容量详情`"
    :title="sentence"
    @click="emit('open', $event)"
  >
    <span class="cap-head">
      <span class="cap-title">存储空间</span>
      <span class="cap-pct">{{ pctText }}</span>
    </span>
    <span class="meter" aria-hidden="true">
      <i v-if="pct !== null" :class="level" :style="{ width: pct + '%' }"></i>
    </span>
    <span class="cap-sub">{{ pct === null ? '容量未知' : `已用 ${formatBytes(used)} / ${formatBytes(total)}` }}</span>
  </button>
</template>

<script setup>
import { computed } from 'vue'
import { capacityStore, pct, level } from '../store/capacity'
import { formatBytes, usageSentence } from '../utils/format'

const emit = defineEmits(['open'])

const used = computed(() => (capacityStore.data ? capacityStore.data.used : null))
const total = computed(() => (capacityStore.data ? capacityStore.data.total : null))
const pctText = computed(() => (pct.value === null ? '—' : `${pct.value}%`))
const sentence = computed(() => usageSentence(pct.value, used.value, total.value))
</script>

<style scoped>
.cap-card {
  width: 184px;
  max-width: 100%;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 11px 12px 12px;
  border-radius: 12px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, 0.42);
  box-shadow: none;
  text-align: left;
  transition: background var(--dur-1, 150ms), border-color var(--dur-1, 150ms);
}
.cap-card:hover {
  background: rgba(255, 255, 255, 0.62);
  border-color: var(--line-2);
}
.cap-head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.cap-title { font-size: 11.5px; color: var(--ink-3); letter-spacing: 0.02em; }
.cap-pct { font-size: 12px; font-weight: 600; color: var(--ink); font-variant-numeric: tabular-nums; }
.cap-sub {
  font-size: 11.5px;
  color: var(--ink-2);
  line-height: 1.35;
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-card .meter { width: 100%; }
</style>
