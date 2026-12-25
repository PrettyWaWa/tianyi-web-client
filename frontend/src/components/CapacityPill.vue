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
import { primaryScope, primaryPct, scopeLevel } from '../store/capacity'
import { usageSentence } from '../utils/format'

const emit = defineEmits(['open'])
// 展示域：已融合=合计；未融合=个人云池（无则家庭云），与侧栏卡/环同源
const scope = computed(() => primaryScope.value)
const pct = computed(() => primaryPct.value)
const level = computed(() => scopeLevel(scope.value))
const used = computed(() => (scope.value ? scope.value.used : null))
const total = computed(() => (scope.value ? scope.value.total : null))
const label = computed(() => (scope.value ? scope.value.label : ''))
const sentence = computed(() => usageSentence(pct.value, used.value, total.value, label.value))
</script>

<style scoped>
.cap-pill {
  height: 26px;
  padding: 0 10px;
  gap: 8px;
  border-radius: 999px;
  border: 1px solid var(--separator-strong);
  background: var(--btn-bg);
  box-shadow: none;
  font-size: var(--fs-1);
  font-weight: var(--fw-medium);
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
}
.cap-pill:hover { background: var(--btn-bg-hover); border-color: var(--separator-strong); color: var(--text-1); }
.cap-pill .meter.mini { width: 44px; height: 6px; flex-shrink: 0; }
.cap-pill-text { line-height: 1; font-variant-numeric: tabular-nums; }

/* ≤640 紧凑版：仅 32×6 迷你条 + 百分比 */
@media (max-width: 640px) {
  .cap-pill { padding: 0 9px; gap: 6px; }
  .cap-pill .meter.mini { width: 32px; height: 6px; }
  .cap-pill-text { font-weight: var(--fw-semibold); color: var(--text-1); }
}

@media (pointer: coarse) {
  .cap-pill { height: 36px; padding: 0 12px; }
}
</style>
