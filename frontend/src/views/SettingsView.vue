<template>
  <div class="page-body settings">
    <section class="group">
      <h2 class="group-title">账号</h2>
      <div class="rows">
        <div class="row account">
          <div class="account-info">
            <span class="avatar">
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8a7 7 0 0 1 14 0" /></svg>
            </span>
            <div class="account-text">
              <span class="main">已登录天翼云盘</span>
              <span class="sub">{{ auth && auth.message ? auth.message : '会话已保存在本机' }}</span>
            </div>
          </div>
          <button type="button" class="danger" :disabled="busy" @click="logout">{{ busy ? '退出中…' : '退出登录' }}</button>
        </div>
      </div>
    </section>

    <section class="group">
      <h2 class="group-title">驱动与连接</h2>
      <div class="rows">
        <div class="row"><span class="label">当前驱动</span><span class="value">{{ (auth && (auth.driver_name || auth.driver)) || '—' }}</span></div>
        <div class="row"><span class="label">接入方式</span><span class="value">{{ (auth && auth.driver_transport) || '—' }}</span></div>
        <div class="row"><span class="label">后端地址</span><span class="value mono">{{ (auth && auth.backend_url) || '—' }}</span></div>
        <div class="row"><span class="label">登录存储</span><span class="value mono">{{ (auth && auth.login_storage) || '—' }}</span></div>
      </div>
    </section>

    <!-- 已启用插件贡献的设置分组（如「存储空间」） -->
    <section v-for="s in settingsSections" :key="s.pluginId + ':' + s.id" class="group">
      <h2 class="group-title">{{ s.title }}</h2>
      <component :is="s.component" />
    </section>

    <p v-if="error" class="msg err" role="alert">{{ error }}</p>
  </div>
</template>

<script setup>
import { ref } from 'vue'
import { api } from '../api'
import { settingsSections } from '../plugins/registry'
import { resetCapacity } from '../store/capacity'

defineProps({ auth: Object })
const emit = defineEmits(['refresh'])

const busy = ref(false)
const error = ref('')

async function logout() {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await api.logout()
    resetCapacity()
    emit('refresh')
  } catch (e) {
    error.value = `退出登录失败：${e?.message || '网络异常'}`
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.settings { display: block; }

.group { margin-bottom: 22px; }
.group:last-of-type { margin-bottom: 4px; }
/* 分组标题：01 §3 title-3 阶梯（17px / 590） */
.group-title {
  font-size: var(--fs-5);
  font-weight: var(--fw-semibold);
  line-height: 1.35;
  color: var(--text-1);
  margin: 0 2px 10px;
}
/* 分组行容器：.l2 内嵌语义（surface-2 底 + 1px separator + radius-l） */
.rows {
  border: 1px solid var(--separator);
  border-radius: var(--radius-l);
  background: var(--surface-2);
  overflow: hidden;
}

.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 48px;
  padding: 11px 16px;
  border-bottom: 1px solid var(--separator);
  font-size: var(--fs-3);
}
.row:last-child { border-bottom: none; }
.label { color: var(--text-2); flex-shrink: 0; }
.value { text-align: right; color: var(--text-1); overflow-wrap: anywhere; }
.value.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: var(--fs-2);
  color: var(--text-2);
}

.account { padding: 13px 16px; }
.account-info { display: flex; align-items: center; gap: 12px; min-width: 0; }
/* 头像占位：§2.5 中性底（fill-2）+ text-2 人形线图标 */
.avatar {
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: var(--fill-2);
  color: var(--text-2);
}
.avatar svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.account-text { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
.account-text .main { font-size: var(--fs-3); font-weight: var(--fw-medium); }
.account-text .sub { font-size: var(--fs-2); line-height: 1.5; color: var(--text-2); overflow-wrap: anywhere; }
.account button { flex-shrink: 0; padding: 6px 11px; font-size: var(--fs-2); }

.msg { margin-top: 4px; font-size: var(--fs-2); }
.msg.err { color: var(--danger); }

@media (max-width: 640px) {
  .account { flex-direction: column; align-items: flex-start; gap: 12px; }
  .account button { align-self: stretch; justify-content: center; }
}
</style>
