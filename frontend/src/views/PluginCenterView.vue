<template>
  <div class="page-body plugin-center">
    <p class="lede">启用或停用扩展能力；插件贡献导航、面板与文件操作槽位。</p>

    <div v-if="!plugins.length" class="empty">
      <span class="empty-icon" aria-hidden="true">
        <svg viewBox="0 0 24 24">
          <path d="M10 4.5a1.5 1.5 0 0 1 3 0V6h2.5A1.5 1.5 0 0 1 17 7.5V10h1.5a1.5 1.5 0 0 1 0 3H17v2.5a1.5 1.5 0 0 1-1.5 1.5H13v-1.5a1.5 1.5 0 0 0-3 0V17H7.5A1.5 1.5 0 0 1 6 15.5V13H4.5a1.5 1.5 0 0 1 0-3H6V7.5A1.5 1.5 0 0 1 7.5 6H10V4.5Z" />
        </svg>
      </span>
      <div>
        <p class="empty-title">还没有安装插件</p>
        <p class="empty-sub">已安装的扩展能力会出现在这里</p>
      </div>
    </div>

    <div v-else class="l2 list" role="list">
      <div v-for="p in plugins" :key="p.id" class="prow" role="listitem">
        <span class="picon" aria-hidden="true">
          <svg viewBox="0 0 24 24">
            <path v-for="(d, i) in p.icon" :key="i" :d="d" />
          </svg>
        </span>

        <div class="pmeta">
          <div class="ptitle">
            <span class="pname">{{ p.name }}</span>
            <span v-if="p.version" class="pver">{{ p.version }}</span>
          </div>
          <p class="pdesc" :title="p.description">{{ p.description || '未提供说明' }}</p>
        </div>

        <div class="pact">
          <template v-if="p.status === 'error'">
            <span class="perr" :title="p.error || '加载失败'">加载失败</span>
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
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { plugins, enablePlugin, disablePlugin, retryPlugin } from '../plugins/registry'

function toggle(p) {
  if (p.enabled) disablePlugin(p.id)
  else enablePlugin(p.id)
}

function retry(p) {
  retryPlugin(p.id)
}
</script>

<style scoped>
.lede { font-size: 12.5px; line-height: 1.55; color: var(--ink-2); margin-bottom: 14px; }

.list { display: flex; flex-direction: column; }

.prow {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 64px;
  padding: 13px 16px;
  border-bottom: 1px solid var(--line);
}
.prow:last-child { border-bottom: none; }

.picon {
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border-radius: 10px;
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
.ptitle { display: flex; align-items: baseline; gap: 7px; min-width: 0; }
.pname { font-size: 13.5px; font-weight: 580; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.pver { font-size: 11.5px; color: var(--ink-3); font-variant-numeric: tabular-nums; flex-shrink: 0; }
.pdesc {
  font-size: 12px;
  line-height: 1.45;
  color: var(--ink-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pact { flex-shrink: 0; display: flex; align-items: center; gap: 8px; }
/* 开关按钮：role="switch" + aria-checked，视觉沿用「已启用」胶囊 / 「启用」ghost */
.switch {
  height: 28px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, 0.55);
  color: var(--ink-2);
  font-size: 11.5px;
  font-weight: 550;
  box-shadow: none;
}
.switch:hover { background: #fff; border-color: var(--line-2); color: var(--ink); }
.switch.on {
  border-color: rgba(11, 99, 246, 0.16);
  background: var(--accent-soft);
  color: var(--accent-strong);
}
.switch.on:hover { background: var(--accent-soft-2); border-color: rgba(11, 99, 246, 0.26); color: var(--accent-strong); }
.perr { font-size: 11.5px; font-weight: 550; color: var(--danger); }

.empty {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 22px 18px;
  border: 1px dashed var(--line-2);
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.24);
  color: var(--ink-3);
}
.empty-icon {
  width: 40px;
  height: 40px;
  flex-shrink: 0;
  border-radius: 12px;
  display: grid;
  place-items: center;
  background: rgba(255, 255, 255, 0.5);
  border: 1px solid var(--line);
}
.empty-icon svg {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: var(--ink-3);
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.empty-title { font-size: 13px; font-weight: 550; color: var(--ink-2); }
.empty-sub { margin-top: 3px; font-size: 12px; color: var(--ink-3); }

@media (max-width: 640px) {
  .prow { padding: 12px 12px; gap: 10px; }
  .pdesc { white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
}

@media (pointer: coarse) {
  .switch { height: 36px; }
  .pact button { min-height: 36px; }
}
</style>
