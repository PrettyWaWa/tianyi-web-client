<template>
  <div class="login-page">
    <div class="login-shell glass">
      <!-- 品牌侧：深蓝渐变 + 衬线标题，区别于通用居中卡片 -->
      <aside class="pitch">
        <div class="pitch-brand">
          <span class="mark">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7.2 18a4.3 4.3 0 0 1-.5-8.57A5.8 5.8 0 0 1 18 10.2a4 4 0 0 1 0 7.8H7.2Z" /></svg>
          </span>
          <span>天翼云盘</span>
        </div>

        <div class="pitch-copy">
          <p class="eyebrow">网页客户端</p>
          <h1>云端文件，<br />随手可取。</h1>
          <p class="lede">登录后浏览你的个人云目录，选中文件即可获取下载直链。</p>
        </div>

        <p class="pitch-foot">登录会话只保存在这台电脑上</p>
        <svg class="pitch-art" viewBox="0 0 220 150" aria-hidden="true">
          <path d="M52 118a32 32 0 0 1-4-63.7A45 45 0 0 1 134 62a32 32 0 0 1 10 56H52Z" />
        </svg>
      </aside>

      <!-- 登录表单侧 -->
      <section class="panel">
        <div class="mobile-brand">
          <span class="mark">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7.2 18a4.3 4.3 0 0 1-.5-8.57A5.8 5.8 0 0 1 18 10.2a4 4 0 0 1 0 7.8H7.2Z" /></svg>
          </span>
          <span>天翼云盘</span>
        </div>

        <div class="panel-head">
          <h2>登录</h2>
          <p>{{ auth.message || '使用你的天翼云盘账号继续' }}</p>
        </div>

        <div class="tabs" role="tablist" aria-label="登录方式">
          <button
            class="tab" :class="{ active: mode === 'pwd' }"
            role="tab" :aria-selected="mode === 'pwd'" :disabled="busy"
            @click="switchMode('pwd')"
          >账号密码</button>
          <button
            class="tab" :class="{ active: mode === 'qr' }"
            role="tab" :aria-selected="mode === 'qr'" :disabled="busy"
            @click="switchMode('qr')"
          >扫码登录</button>
        </div>

        <!-- 账号密码 -->
        <div v-if="mode === 'pwd'" class="pane">
          <template v-if="pwd.state !== 'need_captcha' && pwd.state !== 'need_sms'">
            <label class="field">
              <span>账号</span>
              <input
                v-model.trim="pwd.username"
                type="text"
                placeholder="手机号 / 189.cn 邮箱账号"
                autocomplete="username"
                @keyup.enter="login"
              />
            </label>
            <label class="field">
              <span>密码</span>
              <input
                v-model="pwd.password"
                type="password"
                placeholder="密码"
                autocomplete="current-password"
                @keyup.enter="login"
              />
            </label>
            <button class="primary submit" :disabled="!pwd.username || !pwd.password || busy" @click="login">
              {{ busy ? '登录中…' : '登录' }}
            </button>
          </template>

          <!-- 图形验证码 -->
          <template v-if="pwd.state === 'need_captcha'">
            <p class="tip">为确认是本人操作，请输入图片中的验证码。</p>
            <img
              :src="pwd.captchaImage"
              class="captcha"
              alt="图形验证码"
              title="点击刷新验证码"
              @click="refreshCaptcha"
            />
            <label class="field">
              <span>验证码</span>
              <input
                v-model.trim="pwd.validateCode"
                type="text"
                placeholder="输入图片中的字符"
                @keyup.enter="submitCaptcha"
              />
            </label>
            <div class="btn-row">
              <button class="primary" :disabled="!pwd.validateCode || busy" @click="submitCaptcha">提交</button>
              <button :disabled="busy" @click="resetPwd">取消</button>
            </div>
          </template>

          <!-- 短信二次校验 -->
          <template v-if="pwd.state === 'need_sms'">
            <p class="sms-tip">{{ pwd.message }}</p>
            <label class="field">
              <span>短信验证码</span>
              <input
                v-model.trim="pwd.smsCode"
                type="text"
                inputmode="numeric"
                maxlength="6"
                placeholder="6 位数字"
                @keyup.enter="submitSms"
              />
            </label>
            <div class="btn-row">
              <button class="primary" :disabled="!pwd.smsCode || busy" @click="submitSms">确认</button>
              <button :disabled="busy" @click="resetPwd">取消</button>
            </div>
          </template>

          <p v-if="pwd.message && pwd.state !== 'need_sms'" class="msg" :class="{ err: pwd.state === 'failed' }">
            {{ pwd.message }}
          </p>
        </div>

        <!-- 扫码登录 -->
        <div v-else class="pane qr-pane">
          <template v-if="!qr.image">
            <div class="qr-empty">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h3v3h-3zM19 19h1v1h-1z" />
              </svg>
            </div>
            <button class="primary" :disabled="busy" @click="startQr">
              {{ busy ? '生成中…' : '生成登录二维码' }}
            </button>
            <p class="tip">打开天翼云盘 App，使用扫一扫登录</p>
          </template>
          <template v-else>
            <div class="qr-frame" :class="{ dim: qr.state === 'expired' }">
              <img :src="qr.image" alt="登录二维码" />
            </div>
            <p class="qr-state" :class="[qr.state, { retrying: qr.retrying }]">{{ qr.stateText }}</p>
            <button v-if="qr.state === 'expired' || qr.state === 'failed'" :disabled="busy" @click="startQr">
              刷新二维码
            </button>
            <p v-else class="tip">打开天翼云盘 App，扫一扫登录</p>
          </template>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup>
import { onBeforeUnmount, reactive, ref } from 'vue'
import QRCode from 'qrcode'
import { api } from '../api'

defineProps({ auth: Object })
const emit = defineEmits(['refresh'])

const mode = ref('pwd')
const busy = ref(false)
const pwd = reactive({
  username: '', password: '', validateCode: '', smsCode: '',
  state: 'idle', message: '', captchaImage: '', mobile: '', loginId: ''
})
const emptyQr = () => ({ image: '', loginId: '', state: '', stateText: '', retrying: false })
const qr = ref(emptyQr())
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
let pollToken = 0
let qrGenSeq = 0
let pollFailures = 0

function switchMode(m) {
  if (busy.value || mode.value === m) return
  stopPoll()
  qrGenSeq++
  qr.value = emptyQr()
  mode.value = m
}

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
  qr.value = emptyQr()
  try {
    const r = await api.qrGenerate()
    const image = await QRCode.toDataURL(r.qr_url, { width: 200, margin: 1 })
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
    if (e?.status === 409) {
      stopPoll()
      qr.value.retrying = false
      qr.value.state = 'expired'
      qr.value.stateText = e?.message || '二维码已失效，请刷新'
      return
    }
    pollFailures += 1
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
</script>

<style scoped>
.login-page {
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 24px;
  overflow-y: auto;
}

.login-shell {
  margin: auto;
  width: 100%;
  max-width: 880px;
  min-width: 0;
  min-height: 540px;
  display: grid;
  grid-template-columns: 1.05fr 1fr;
  overflow: hidden;
  border-radius: var(--radius-2xl);
}

/* ---- 左侧品牌区：中性材质（红线：禁彩色渐变/蓝染背景）---- */
.pitch {
  position: relative;
  overflow: hidden;
  padding: 34px 34px 28px;
  display: flex;
  flex-direction: column;
  color: var(--text-1);
  background: var(--surface-2);
}
.pitch::after {
  content: "";
  position: absolute;
  right: -110px;
  bottom: -130px;
  width: 360px;
  height: 360px;
  border-radius: 50%;
  border: 1px solid var(--separator);
  box-shadow: 0 0 0 46px var(--fill-1);
  pointer-events: none;
}
.pitch-brand { display: flex; align-items: center; gap: 10px; font-size: var(--fs-4); font-weight: var(--fw-semibold); letter-spacing: 0.08em; }
.pitch-brand .mark {
  width: 32px; height: 32px; border-radius: var(--radius-m); display: grid; place-items: center;
  background: var(--accent-soft);
  border: 1px solid var(--accent-soft-2);
}
.pitch-brand .mark svg, .mobile-brand .mark svg { width: 18px; height: 18px; fill: var(--accent); }

.pitch-copy { margin-top: auto; margin-bottom: auto; padding: 28px 0; position: relative; z-index: 1; }
.eyebrow { font-size: var(--fs-1); letter-spacing: 0.32em; color: var(--text-3); margin-bottom: 16px; }
.pitch h1 {
  font-family: "Songti SC", "STSong", "Noto Serif SC", "Source Han Serif SC", "SimSun", serif;
  font-size: 36px;
  line-height: 1.32;
  font-weight: var(--fw-semibold);
  letter-spacing: 0.03em;
  color: var(--text-1);
}
.lede { margin-top: 16px; max-width: 270px; font-size: var(--fs-3); line-height: 1.75; color: var(--text-2); }
.pitch-foot { position: relative; z-index: 1; font-size: var(--fs-1); color: var(--text-3); letter-spacing: 0.03em; }
.pitch-art {
  position: absolute;
  right: -34px;
  bottom: 22px;
  width: 250px;
  height: auto;
  fill: var(--fill-1);
  stroke: var(--separator-strong);
  stroke-width: 1.1;
  pointer-events: none;
}

/* ---- 右侧表单区 ---- */
.panel {
  padding: 36px 38px 32px;
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow-y: auto;
}
.mobile-brand { display: none; align-items: center; gap: 9px; margin-bottom: 22px; font-size: var(--fs-4); font-weight: var(--fw-semibold); letter-spacing: 0.04em; }
.mobile-brand .mark {
  width: 30px; height: 30px; border-radius: var(--radius-m); display: grid; place-items: center;
  background: var(--accent-soft);
  border: 1px solid var(--accent-soft-2);
}

.panel-head h2 { font-size: var(--fs-6); font-weight: var(--fw-semibold); letter-spacing: 0.02em; }
.panel-head p { margin-top: 6px; font-size: var(--fs-2); line-height: 1.55; color: var(--text-2); }

.tabs { display: flex; gap: 24px; margin-top: 26px; border-bottom: 1px solid var(--separator); }
.tab {
  border: none;
  border-bottom: 2px solid transparent;
  border-radius: 0;
  background: transparent;
  padding: 0 0 10px;
  margin-bottom: -1px;
  font-size: var(--fs-3);
  color: var(--text-3);
  font-weight: var(--fw-medium);
}
.tab:hover { background: transparent; border-color: transparent; border-bottom-color: transparent; color: var(--text-2); box-shadow: none; }
.tab.active { color: var(--text-1); font-weight: var(--fw-semibold); border-bottom-color: var(--accent); }
.tab:disabled { opacity: 0.45; }

.pane { padding-top: 22px; display: flex; flex-direction: column; gap: 14px; }
.field { display: flex; flex-direction: column; gap: 6px; }
.field > span { font-size: var(--fs-2); font-weight: var(--fw-medium); color: var(--text-2); letter-spacing: 0.02em; }
.submit { height: 40px; justify-content: center; font-size: var(--fs-3); margin-top: 4px; }
.tip { font-size: var(--fs-2); line-height: 1.6; color: var(--text-3); }

.captcha { height: 44px; width: fit-content; max-width: 100%; border-radius: var(--radius-s); border: 1px solid var(--separator); background: var(--surface); cursor: pointer; }
.sms-tip { font-size: var(--fs-3); line-height: 1.6; color: var(--text-2); }
.btn-row { display: flex; gap: 10px; }
.btn-row button { flex: 1; justify-content: center; height: 38px; }
.msg { font-size: var(--fs-2); line-height: 1.55; color: var(--ok-text); }
.msg.err { color: var(--danger); }

.qr-pane { align-items: center; text-align: center; padding-top: 26px; }
.qr-empty {
  width: 132px; height: 132px; border-radius: var(--radius-xl); display: grid; place-items: center;
  background: var(--surface-2); border: 1px dashed var(--separator-strong);
}
.qr-empty svg { width: 48px; height: 48px; fill: none; stroke: var(--text-3); stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
.qr-frame { padding: 10px; background: var(--surface); border-radius: var(--radius-xl); box-shadow: var(--shadow-1); }
.qr-frame img { display: block; width: 188px; height: 188px; }
.qr-frame.dim { opacity: 0.42; }
.qr-state { font-size: var(--fs-3); color: var(--text-2); }
.qr-state.confirmed { color: var(--ok-text); font-weight: var(--fw-semibold); }
.qr-state.retrying { color: var(--warn-text); }
.qr-state.failed, .qr-state.expired { color: var(--danger); }
.qr-pane .primary { justify-content: center; min-width: 160px; height: 40px; }

@media (max-width: 780px) {
  .login-page { padding: 16px; }
  .login-shell { grid-template-columns: 1fr; min-height: 0; max-width: 430px; }
  .pitch { display: none; }
  .mobile-brand { display: flex; }
  .panel { padding: 28px 24px 26px; }
}
</style>
