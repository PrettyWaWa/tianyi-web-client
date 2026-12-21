<template>
  <div class="settings glass">
    <h2>连接设置</h2>
    <div class="card">
      <div class="status-line">
        <span class="dot" :class="auth.logged_in ? 'ok' : 'warn'"></span>
        <span>{{ auth.message || '未连接' }}</span>
      </div>

      <!-- 密码登录（推荐：云电脑环境无需扫码） -->
      <div class="section">
        <h3>账号密码登录</h3>
        <p class="hint">使用天翼云盘账号登录。若触发风控会要求图形验证码或短信二次校验，按页面提示操作即可。</p>
        <div v-if="pwd.state !== 'need_captcha' && pwd.state !== 'need_sms'" class="form-row">
          <input v-model="pwd.username" type="text" placeholder="手机号 / 189.cn 邮箱账号" autocomplete="username" />
          <input v-model="pwd.password" type="password" placeholder="密码" autocomplete="current-password" />
          <button class="primary" :disabled="!pwd.username || !pwd.password || busy" @click="login">
            {{ busy ? '登录中...' : '登录' }}
          </button>
        </div>

        <!-- 图形验证码 -->
        <div v-if="pwd.state === 'need_captcha'" class="form-row col">
          <img :src="pwd.captchaImage" class="captcha" title="点击刷新验证码" @click="refreshCaptcha" />
          <input v-model="pwd.validateCode" type="text" placeholder="输入图片中的验证码" @keyup.enter="submitCaptcha" />
          <div class="btn-row">
            <button class="primary" :disabled="!pwd.validateCode || busy" @click="submitCaptcha">提交</button>
            <button @click="resetPwd">取消</button>
          </div>
        </div>

        <!-- 短信二次校验 -->
        <div v-if="pwd.state === 'need_sms'" class="form-row col">
          <p class="sms-tip">{{ pwd.message }}</p>
          <input v-model="pwd.smsCode" type="text" inputmode="numeric" maxlength="6" placeholder="6 位短信验证码" @keyup.enter="submitSms" />
          <div class="btn-row">
            <button class="primary" :disabled="!pwd.smsCode || busy" @click="submitSms">确认</button>
            <button @click="resetPwd">取消</button>
          </div>
        </div>

        <p v-if="pwd.message && pwd.state !== 'need_sms'" class="msg" :class="{ err: pwd.state === 'failed' }">{{ pwd.message }}</p>
      </div>

      <!-- 扫码登录 -->
      <div class="section">
        <h3>App 扫码登录（备选）</h3>
        <p class="hint">需要手机端天翼云盘 App 配合；云电脑环境下建议使用上方密码登录。</p>
        <button v-if="!qr.image" :disabled="busy" @click="startQr">生成登录二维码</button>
        <div v-if="qr.image" class="qr-panel">
          <img :src="qr.image" alt="登录二维码" class="qr-img" :class="{ expired: qr.state === 'expired' }" />
          <p class="qr-state" :class="[qr.state, { retrying: qr.retrying }]">{{ qr.stateText }}</p>
          <button v-if="qr.state === 'expired' || qr.state === 'failed'" :disabled="busy" @click="startQr">刷新二维码</button>
        </div>
      </div>
    </div>

    <h2>驱动信息</h2>
    <div class="card meta-card">
      <div class="kv"><span>当前驱动</span><span>{{ auth.driver_name || auth.driver || '—' }}</span></div>
      <div class="kv"><span>接入方式</span><span>{{ auth.driver_transport || '—' }}</span></div>
      <div class="kv"><span>后端地址</span><span>{{ auth.backend_url || '—' }}</span></div>
      <div class="kv"><span>登录存储</span><span>{{ auth.login_storage || '—' }}</span></div>
      <div class="kv"><span>断开连接</span><span><button @click="logout">退出登录</button></span></div>
    </div>
  </div>
</template>

<script setup>
import { onBeforeUnmount, reactive, ref } from 'vue'
import QRCode from 'qrcode'
import { api } from '../api'

const props = defineProps({ auth: Object })
const emit = defineEmits(['refresh'])

const busy = ref(false)
const pwd = reactive({
  username: '', password: '', validateCode: '', smsCode: '',
  state: 'idle', message: '', captchaImage: '', mobile: '', loginId: ''
})
const qr = ref({ image: '', loginId: '', state: '', stateText: '', retrying: false })
const POLL_INTERVAL = 2000
const MAX_POLL_FAILURES = 3
const QR_STATE_TEXT = {
  waiting: '等待扫码',
  scanned: '已扫描，请在手机上确认',
  confirmed: '登录成功',
  expired: '二维码已过期，请刷新',
  failed: '扫码状态异常'
}
let pollTimer = null
let pollToken = 0 // 每次启动/停止轮询递增，屏蔽迟到的旧轮询响应
let qrGenSeq = 0 // 防止重复点击生成/刷新二维码时旧结果覆盖新状态
let pollFailures = 0

// ---------- 密码登录 ----------
async function login() {
  busy.value = true
  pwd.message = ''
  try {
    const r = await api.passwordLogin(pwd.username, pwd.password)
    applyStep(r)
    if (r.state === 'ok') {
      pwd.password = ''
      emit('refresh')
    }
  } catch (e) {
    pwd.state = 'failed'
    pwd.message = e.message
  }
  busy.value = false
}

async function refreshCaptcha() {
  // 刷新验证码：重新走一遍登录初始化，拿到新的 login_id
  busy.value = true
  try {
    const r = await api.passwordLogin(pwd.username, pwd.password)
    applyStep(r)
  } catch (e) {
    pwd.state = 'failed'
    pwd.message = e.message
  }
  busy.value = false
}

async function submitCaptcha() {
  busy.value = true
  pwd.message = ''
  try {
    const r = await api.submitCaptcha(pwd.loginId, pwd.validateCode)
    applyStep(r)
    if (r.state === 'ok') {
      pwd.validateCode = ''
      pwd.password = ''
      emit('refresh')
    } else if (r.state !== 'need_captcha') {
      pwd.state = 'failed'
    }
  } catch (e) {
    pwd.state = 'failed'
    pwd.message = e.message
  }
  busy.value = false
}

async function submitSms() {
  busy.value = true
  pwd.message = ''
  try {
    const r = await api.smsSubmit(pwd.loginId, pwd.smsCode)
    applyStep(r)
    if (r.state === 'ok') {
      pwd.smsCode = ''
      pwd.password = ''
      emit('refresh')
    }
  } catch (e) {
    pwd.state = 'failed'
    pwd.message = e.message
  }
  busy.value = false
}

function applyStep(r) {
  pwd.state = r.state
  pwd.message = r.message
  pwd.captchaImage = r.captcha_image || ''
  pwd.mobile = r.mobile || ''
  pwd.loginId = r.login_id || ''
}

function resetPwd() {
  pwd.state = 'idle'
  pwd.message = ''
  pwd.validateCode = ''
  pwd.smsCode = ''
  pwd.captchaImage = ''
  pwd.loginId = ''
}

// ---------- 扫码登录 ----------
async function startQr() {
  const genSeq = ++qrGenSeq
  stopPoll()
  const token = pollToken
  busy.value = true
  qr.value = { image: '', loginId: '', state: '', stateText: '', retrying: false }
  try {
    const r = await api.qrGenerate()
    const image = await QRCode.toDataURL(r.qr_url, { width: 200, margin: 1 })
    // 生成期间被新的刷新/卸载/退出登录取代，丢弃本次结果
    if (genSeq !== qrGenSeq || token !== pollToken) return
    qr.value = { image, loginId: r.login_id, state: 'waiting', stateText: '等待扫码', retrying: false }
    pollFailures = 0
    schedulePoll(token)
  } catch (e) {
    if (genSeq !== qrGenSeq || token !== pollToken) return
    qr.value = { image: '', loginId: '', state: 'failed', stateText: e?.message || '生成二维码失败', retrying: false }
  } finally {
    if (genSeq === qrGenSeq) busy.value = false
  }
}

function schedulePoll(token) {
  if (token !== pollToken) return
  if (pollTimer) clearTimeout(pollTimer)
  // 上一次请求结束后再排下一次，避免慢请求时 setInterval 叠加并发轮询
  pollTimer = setTimeout(() => {
    pollTimer = null
    poll(token)
  }, POLL_INTERVAL)
}

async function poll(token) {
  if (token !== pollToken || !qr.value.loginId) return
  try {
    const r = await api.qrPoll(qr.value.loginId)
    if (token !== pollToken) return
    pollFailures = 0
    qr.value.retrying = false
    qr.value.state = r.state
    qr.value.stateText = r.message || QR_STATE_TEXT[r.state] || ''
    if (r.state === 'confirmed') {
      stopPoll()
      qr.value.stateText = '登录成功'
      emit('refresh')
      return
    }
    if (r.state === 'expired' || r.state === 'failed') {
      stopPoll()
      return
    }
  } catch (e) {
    if (token !== pollToken) return
    // 409 = 登录流程已失效或被清理，重试无意义，直接提示刷新
    if (e?.status === 409) {
      stopPoll()
      qr.value.retrying = false
      qr.value.state = 'expired'
      qr.value.stateText = e?.message || '二维码已失效，请刷新'
      return
    }
    pollFailures += 1
    // 连续失败达到上限才终止；单次网络抖动保留二维码并继续轮询
    if (pollFailures >= MAX_POLL_FAILURES) {
      stopPoll()
      qr.value.retrying = false
      qr.value.state = 'failed'
      qr.value.stateText = `轮询失败（连续 ${pollFailures} 次）：${e?.message || '网络异常'}`
      return
    }
    qr.value.retrying = true
    qr.value.stateText = `网络波动，正在重试（${pollFailures}/${MAX_POLL_FAILURES}）…`
  }
  schedulePoll(token)
}

function stopPoll() {
  pollToken++
  if (pollTimer) { clearTimeout(pollTimer); pollTimer = null }
}
onBeforeUnmount(() => {
  qrGenSeq++
  stopPoll()
})

async function logout() {
  await api.logout()
  stopPoll()
  resetPwd()
  qr.value = { image: '', loginId: '', state: '', stateText: '', retrying: false }
  emit('refresh')
}
</script>

<style scoped>
.settings { flex: 1; overflow-y: auto; padding: 20px 22px; }
h2 { font-size: 15px; font-weight: 600; margin-bottom: 10px; }
.card { border-radius: var(--glass-radius); background: rgba(255,255,255,0.06); padding: 16px 18px; margin-bottom: 20px; }
.status-line { display: flex; align-items: center; gap: 8px; font-size: 13px; padding-bottom: 12px; border-bottom: 1px solid rgba(255,255,255,0.08); }
.dot { width: 8px; height: 8px; border-radius: 50%; }
.dot.ok { background: #52d47f; }
.dot.warn { background: #ffb84e; }
.section { padding-top: 14px; }
h3 { font-size: 13.5px; font-weight: 600; margin-bottom: 6px; }
.hint { font-size: 12px; color: var(--fg-dim); margin-bottom: 10px; line-height: 1.5; }
.form-row { display: flex; gap: 10px; margin-bottom: 8px; }
.form-row.col { flex-direction: column; align-items: flex-start; gap: 8px; }
.form-row.col input { width: 100%; }
.captcha { border-radius: 8px; background: #fff; height: 40px; cursor: pointer; }
.sms-tip { font-size: 13px; color: var(--accent); }
.btn-row { display: flex; gap: 10px; }
.msg { margin-top: 8px; font-size: 12px; color: #7ee2a0; }
.msg.err { color: #ffb3b3; }
.qr-panel { display: flex; flex-direction: column; align-items: center; gap: 10px; margin-top: 12px; }
.qr-img { border-radius: 12px; background: #fff; padding: 6px; }
.qr-img.expired { opacity: 0.35; }
.qr-state { font-size: 13px; color: var(--fg-dim); }
.qr-state.confirmed { color: #7ee2a0; }
.qr-state.retrying { color: #ffb84e; }
.qr-state.failed, .qr-state.expired { color: #ffb3b3; }
.meta-card .kv { display: flex; justify-content: space-between; align-items: center; padding: 8px 0; font-size: 13px; border-bottom: 1px solid rgba(255,255,255,0.08); }
.meta-card .kv:last-child { border-bottom: none; }
.meta-card .kv span:first-child { color: var(--fg-dim); }
</style>
