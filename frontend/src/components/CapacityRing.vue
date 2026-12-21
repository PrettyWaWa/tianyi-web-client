<template>
  <button
    type="button"
    class="cap-ring"
    :aria-label="`${sentence}，查看容量详情`"
    :title="sentence"
    @click="emit('open', $event)"
  >
    <svg viewBox="0 0 32 32" role="img" :aria-label="sentence">
      <circle class="ring-track" cx="16" cy="16" r="13" />
      <circle
        v-if="pct !== null"
        class="ring-fill"
        :class="level"
        cx="16"
        cy="16"
        r="13"
        :stroke-dasharray="C"
        :stroke-dashoffset="offset"
        transform="rotate(-90 16 16)"
      />
    </svg>
  </button>
</template>

<script setup>
import { computed } from 'vue'
import { primaryScope, primaryPct, scopeLevel } from '../store/capacity'
import { usageSentence } from '../utils/format'

const emit = defineEmits(['open'])

const C = 2 * Math.PI * 13
// 展示域：已融合=合计；未融合=个人云池（无则家庭云），与侧栏卡/胶囊同源
const scope = computed(() => primaryScope.value)
const pct = computed(() => primaryPct.value)
const level = computed(() => scopeLevel(scope.value))
const used = computed(() => (scope.value ? scope.value.used : null))
const total = computed(() => (scope.value ? scope.value.total : null))
const label = computed(() => (scope.value ? scope.value.label : ''))

const offset = computed(() => {
  if (pct.value === null) return C
  const p = Math.max(0, Math.min(100, pct.value))
  return C * (1 - p / 100)
})

// 与 progressbar 的 aria-valuetext 同源：未知时为「容量未知」（未融合时带域前缀）
const sentence = computed(() => usageSentence(pct.value, used.value, total.value, label.value))
</script>

<style scoped>
.cap-ring {
  width: 32px;
  height: 32px;
  padding: 0;
  display: grid;
  place-items: center;
  border-radius: 50%;
  border: none;
  background: transparent;
  box-shadow: none;
}
.cap-ring:hover { background: rgba(255, 255, 255, 0.6); }
.cap-ring svg { width: 32px; height: 32px; display: block; }
.ring-track {
  fill: none;
  stroke: rgba(14, 31, 56, 0.1);
  stroke-width: 3;
}
.ring-fill {
  fill: none;
  stroke: var(--accent);
  stroke-width: 3;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--dur-3, 240ms) cubic-bezier(0.4, 0, 0.2, 1), stroke var(--dur-1, 150ms);
}
.ring-fill.warn { stroke: #b45309; }
.ring-fill.danger { stroke: #c9332b; }

@media (pointer: coarse) {
  .cap-ring { width: 44px; height: 44px; }
  .cap-ring svg { width: 32px; height: 32px; }
}

@media (prefers-reduced-motion: reduce) {
  .ring-fill { transition: none; }
}
</style>
