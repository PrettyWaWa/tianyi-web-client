<template>
  <button
    type="button"
    class="cap-pill"
    :aria-label="`${sentence}，查看容量详情`"
    :title="sentence"
    @click="emit('open', $event)"
  >
    <span v-if="pct !== null" class="meter mini" aria-hidden="true">
      <i :class="level" :style="{ width: pct + '%' }"></i>
    </span>
    <span class="cap-pill-text">{{ pct === null ? '—' : pct + '%' }}</span>
  </button>
</template>

<script setup>
import { computed } from 'vue'
import { capacityStore, pct, level } from '../store/capacity'
import { usageSentence } from '../utils/format'

const emit = defineEmits(['open'])
const used = computed(() => (capacityStore.data ? capacityStore.data.used : null))
const total = computed(() => (capacityStore.data ? capacityStore.data.total : null))
const sentence = computed(() => usageSentence(pct.value, used.value, total.value))
</script>

<style scoped>
.cap-pill {
  height: 26px;
  padding: 0 10px;
  gap: 8px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, 0.5);
  box-shadow: none;
  font-size: 11.5px;
  font-weight: 550;
  color: var(--ink-2);
  font-variant-numeric: tabular-nums;
}
.cap-pill:hover { background: #fff; border-color: var(--line-2); color: var(--ink); }
.cap-pill .meter.mini { width: 44px; height: 6px; flex-shrink: 0; }
.cap-pill-text { line-height: 1; font-variant-numeric: tabular-nums; }

/* ≤640 紧凑版：仅 32×6 迷你条 + 11.5/600 百分比 */
@media (max-width: 640px) {
  .cap-pill { padding: 0 9px; gap: 6px; }
  .cap-pill .meter.mini { width: 32px; height: 6px; }
  .cap-pill-text { font-weight: 600; color: var(--ink); }
}

@media (pointer: coarse) {
  .cap-pill { height: 36px; padding: 0 12px; }
}
</style>
