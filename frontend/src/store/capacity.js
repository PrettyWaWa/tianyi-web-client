// 容量 store：模块级单例，全应用共享同一份 /api/capacity 数据。
// 约束：
//  - 并发调用复用同一个 in-flight Promise（去重）；force 刷新在 busy 时同样复用，不重复打接口。
//  - 401 / AUTH_REQUIRED / SESSION_EXPIRED 视为「无容量数据」，静默置 empty，不抛错、不弹 toast。
//  - resetCapacity() 后，在途响应/回调不再改动 state（通过 generation 令牌失效）。
import { computed, reactive } from 'vue'
import { api } from '../api'
import { usedPercent, usageLevel } from '../utils/format'

/** @type {{status:'idle'|'loading'|'ok'|'empty'|'error', data:null|{total:number,used:number,free:number,updated_at:string,merged:boolean,personal?:{total:number,used:number,free:number},family?:{total:number,used:number,free:number}}, error:string}} */
export const capacityStore = reactive({
  status: 'idle',
  data: null,
  error: ''
})

let inflight = null
let generation = 0
let lastOkAt = 0

/** 成功后 3s 内的重复刷新直接忽略（避免连点打接口） */
const REFRESH_COOLDOWN = 3000

function toNumber(v) {
  const n = Number(v)
  return Number.isFinite(n) ? n : null
}

/** 规范化单个容量域（合计 / personal / family 通用）；total 缺失或 <=0 视为无数据 */
function normalizeBucket(raw) {
  if (!raw || typeof raw !== 'object') return null
  const t = toNumber(raw.total)
  if (t === null || t <= 0) return null
  let u = toNumber(raw.used)
  if (u === null || u < 0) u = 0
  if (u > t) u = t
  let f = toNumber(raw.free)
  if (f === null || f < 0) f = Math.max(t - u, 0)
  return { total: t, used: u, free: f }
}

/** 规范化接口返回；total 缺失/<=0 视为无数据，返回 null。
 *  明细域（personal / family）原样保留结构，供抽屉与设置页展示明细行。 */
function normalize(raw) {
  if (!raw || typeof raw !== 'object') return null
  const total = toNumber(raw.total)
  if (total === null || total <= 0) return null
  let used = toNumber(raw.used)
  if (used === null || used < 0) used = 0
  if (used > total) used = total
  let free = toNumber(raw.free)
  if (free === null || free < 0) free = Math.max(total - used, 0)
  const out = {
    total,
    used,
    free,
    updated_at: typeof raw.updated_at === 'string' ? raw.updated_at : '',
    // 存储融合标记：缺失/非 false 一律按「已融合」处理（合计单池）
    merged: raw.merged !== false
  }
  // family 未开通时后端省略该字段；mock 驱动只返回 personal。
  // 已融合账户下 total/used/free 即合计；未融合账户下 personal / family 是两个独立容量池。
  const personal = normalizeBucket(raw.personal)
  const family = normalizeBucket(raw.family)
  if (personal) out.personal = personal
  if (family) out.family = family
  return out
}

function isAuthError(e) {
  if (!e) return false
  if (e.status === 401) return true
  return e.code === 'AUTH_REQUIRED' || e.code === 'SESSION_EXPIRED' || e.code === 'HTTP_401'
}

function start() {
  const gen = generation
  capacityStore.status = 'loading'
  capacityStore.error = ''
  const task = (async () => {
    try {
      const raw = await api.capacity()
      if (gen !== generation) return capacityStore
      const data = normalize(raw)
      if (data) {
        capacityStore.data = data
        capacityStore.status = 'ok'
        capacityStore.error = ''
        lastOkAt = Date.now()
      } else {
        capacityStore.data = null
        capacityStore.status = 'empty'
        capacityStore.error = ''
      }
    } catch (e) {
      if (gen !== generation) return capacityStore
      if (isAuthError(e)) {
        // 未登录 / 会话失效：静默降级为「无数据」，不打扰用户
        capacityStore.data = null
        capacityStore.status = 'empty'
        capacityStore.error = ''
      } else {
        // 非鉴权错误：保留旧数据（若有），仅记录错误供面板展示
        capacityStore.status = 'error'
        capacityStore.error = (e && e.message) ? String(e.message) : '获取容量失败'
      }
    } finally {
      if (gen === generation) inflight = null
    }
    return capacityStore
  })()
  inflight = task
  return task
}

/**
 * 确保已加载容量数据。force=true 时忽略已有数据强制刷新；busy 时直接复用当前请求。
 * @param {boolean} [force]
 */
export function ensureCapacity(force = false) {
  if (inflight) return inflight
  if (!force && (capacityStore.status === 'ok' || capacityStore.status === 'empty')) {
    return Promise.resolve(capacityStore)
  }
  return start()
}

/** 强制刷新（仍在途请求复用；成功后 3s 内的连点直接忽略） */
export function refreshCapacity() {
  if (inflight) return inflight
  if (capacityStore.status === 'ok' && Date.now() - lastOkAt < REFRESH_COOLDOWN) {
    return Promise.resolve(capacityStore)
  }
  return ensureCapacity(true)
}

/** 退出登录 / 切回登录页时清空，并让在途响应失效 */
export function resetCapacity() {
  generation += 1
  inflight = null
  lastOkAt = 0
  capacityStore.status = 'idle'
  capacityStore.data = null
  capacityStore.error = ''
}

/** 已用百分比（0-100 整数），无数据时为 null */
export const pct = computed(() => {
  const d = capacityStore.data
  if (!d) return null
  return usedPercent(d.total, d.used)
})

/** 'ok' | 'warn' | 'danger' */
export const level = computed(() => usageLevel(pct.value))

/** 是否存储融合：data?.merged !== false（无数据/字段缺失一律按已融合处理） */
export const isMerged = computed(() => capacityStore.data?.merged !== false)

/**
 * 紧凑入口（侧栏卡 / 环 / header 胶囊）使用的展示域：
 *  - 已融合：合计 { total, used, free }，label 为空；
 *  - 未融合：个人云池（无 personal 则家庭云池），label 为「个人云」/「家庭云」。
 * 返回对象额外带 label 字段，便于入口标题与 aria 播报同源。
 */
export const primaryScope = computed(() => {
  const d = capacityStore.data
  if (!d) return null
  if (d.merged === false) {
    if (d.personal) return { ...d.personal, label: '个人云' }
    if (d.family) return { ...d.family, label: '家庭云' }
  }
  return { total: d.total, used: d.used, free: d.free, label: '' }
})

/** 某个容量域的已用百分比（0-100 整数）；无数据/非法返回 null */
export function scopePct(bucket) {
  if (!bucket) return null
  return usedPercent(bucket.total, bucket.used)
}

/** 某个容量域的状态级别：'ok' | 'warn' | 'danger' */
export function scopeLevel(bucket) {
  return usageLevel(scopePct(bucket))
}

/** 紧凑入口展示域的百分比 */
export const primaryPct = computed(() => scopePct(primaryScope.value))
