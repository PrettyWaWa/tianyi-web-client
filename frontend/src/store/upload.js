// 上传队列 store：模块级单例。上传引擎在 store 内运行，切换到其他页面不会中断。
// 每个文件独立 tasks 项；运行时上下文（AbortController、已算摘要、会话与已完成分片）
// 放在非响应式 runtime Map 中，避免 Vue 代理 File/AbortController 等宿主对象。
import { reactive } from 'vue'
import { api } from '../api'
import { hashFile, fetchPartTargets, putPart } from '../utils/upload'
import { toast } from './toast'
import { refreshCapacity } from './capacity'

/** 同时进行的文件数上限（每个文件内部再有分片并发） */
const MAX_ACTIVE_FILES = 2
/** 单文件内并发上传分片数 */
const MAX_PART_CONCURRENCY = 3
/** part-urls 单次最多申请的分片数（与后台上限一致） */
const PART_URL_BATCH = 50

export const uploadStore = reactive({
  /** @type {Array<object>} */
  tasks: [],
  /** 每完成一个文件自增，文件页监听后刷新列表 */
  completedSeq: 0,
  /** 最近一次完成文件所在目录 { scope, parentId }，用于文件页只刷新对应目录 */
  completedDir: null
})

/** 活动状态集合（用于 UI 判断与引擎） */
export const ACTIVE_STATUSES = ['queued', 'hashing', 'session', 'uploading', 'committing']

export function isTaskActive(task) {
  return !!task && ACTIVE_STATUSES.includes(task.status)
}

let seq = 0
/** @type {Set<number>} 正在执行 runTask 的任务 id */
const active = new Set()
/** @type {Map<number, object>} 非响应式运行时上下文 */
const runtime = new Map()

function ensureRuntime(task) {
  let rt = runtime.get(task.id)
  if (!rt) {
    rt = {
      running: false,
      canceled: false,
      controller: null,
      hashes: null,
      sessionId: '',
      sliceSize: 0,
      partCount: 0,
      uploaded: new Set(),
      uploadedBytes: 0,
      /** 在途分片的上传进度（分片号 -> 0..1），仅用于汇总进度条 */
      partProgress: new Map()
    }
    runtime.set(task.id, rt)
  }
  return rt
}

function abortError() {
  return new DOMException('上传已取消', 'AbortError')
}

function isAbortError(e) {
  return e?.name === 'AbortError' || e?.code === 20
}

function partSize(rt, task, n) {
  return n < rt.partCount ? rt.sliceSize : task.size - rt.sliceSize * (rt.partCount - 1)
}

function uploadedBytesOf(rt, task) {
  let total = 0
  for (const n of rt.uploaded) total += partSize(rt, task, n)
  for (const [n, ratio] of rt.partProgress) {
    if (!rt.uploaded.has(n)) total += partSize(rt, task, n) * Math.max(0, Math.min(1, ratio))
  }
  return total
}

function syncProgress(task, rt) {
  task.doneParts = rt.uploaded.size
  task.uploadedBytes = uploadedBytesOf(rt, task)
  task.progress = task.size > 0 ? Math.min(1, task.uploadedBytes / task.size) : 0
}

async function runPool(items, limit, worker) {
  let next = 0
  let firstErr = null
  const runners = []
  for (let i = 0; i < Math.min(limit, items.length); i++) {
    runners.push((async () => {
      while (firstErr === null) {
        const idx = next++
        if (idx >= items.length) return
        try {
          await worker(items[idx])
        } catch (e) {
          // 保留真实错误：分片失败会主动 abort 同批其他请求，AbortError 不覆盖原始错误
          if (firstErr === null || (isAbortError(firstErr) && !isAbortError(e))) firstErr = e
          return
        }
      }
    })())
  }
  await Promise.all(runners)
  if (firstErr) throw firstErr
}

/**
 * 加入待上传文件。空文件（0 字节）会被跳过并提示；返回实际入队数量。
 * @param {Iterable<File>} files
 * @param {{scope?: string, parentId?: string}} [target]
 */
export function addUploadFiles(files, target = {}) {
  const scope = target.scope || 'personal'
  const parentId = target.parentId ?? '-11'
  let added = 0
  for (const file of Array.from(files || [])) {
    if (!file) continue
    if (!(file.size > 0)) {
      toast(`「${file.name}」是空文件（0 字节），已跳过`, 'warn')
      continue
    }
    uploadStore.tasks.push({
      id: ++seq,
      name: file.name,
      size: file.size,
      file,
      scope,
      parentId,
      status: 'queued',
      progress: 0,
      uploadedBytes: 0,
      partCount: 0,
      doneParts: 0,
      rapid: false,
      resultName: '',
      result: null,
      error: '',
      createdAt: Date.now()
    })
    added += 1
  }
  pump()
  return added
}

function pump() {
  while (active.size < MAX_ACTIVE_FILES) {
    const next = uploadStore.tasks.find((t) => t.status === 'queued' && !runtime.get(t.id)?.running)
    if (!next) return
    runTask(next)
  }
}

async function runTask(task) {
  const rt = ensureRuntime(task)
  if (rt.running) return
  rt.running = true
  rt.canceled = false
  active.add(task.id)
  const ctl = new AbortController()
  rt.controller = ctl
  try {
    task.error = ''
    const signal = ctl.signal

    // 1) 计算整文件 / 分片 MD5（已算过则复用，重试时跳过）
    if (!rt.hashes) {
      task.status = 'hashing'
      task.progress = 0
      rt.hashes = await hashFile(task.file, {
        signal,
        onProgress: (p) => {
          if (task.status === 'hashing') task.progress = p
        }
      })
    }

    // 2) 创建上传会话（可能秒传直接完成）
    if (!rt.sessionId) {
      task.status = 'session'
      task.progress = 0
      const { md5, sliceMd5, sliceCount, parts } = rt.hashes
      const res = await api.createUploadSession({
        scope: task.scope,
        parentId: task.parentId,
        fileName: task.name,
        fileSize: task.size,
        md5,
        sliceMd5,
        overwrite: false
      })
      if (res.status === 'done') {
        finishTask(task, rt, res.file, { rapid: true })
        return
      }
      if (!res.session_id) throw new Error('上传会话创建失败：缺少会话标识')
      if (res.slice_count !== sliceCount || res.slice_count !== parts.length) {
        throw new Error('服务端分片规格与本地计算不一致，请重试')
      }
      rt.sessionId = res.session_id
      rt.sliceSize = res.slice_size
      rt.partCount = res.slice_count
      rt.uploaded = new Set()
      rt.partProgress = new Map()
      task.partCount = res.slice_count
      task.doneParts = 0
    }

    // 3) 申请分片地址并上传缺失分片（先直传，失败自动回退后端中转）
    task.status = 'uploading'
    rt.partProgress = new Map()
    syncProgress(task, rt)
    const pending = []
    for (let n = 1; n <= rt.partCount; n++) if (!rt.uploaded.has(n)) pending.push(n)

    for (let i = 0; i < pending.length; i += PART_URL_BATCH) {
      if (signal.aborted) throw abortError()
      const batch = pending.slice(i, i + PART_URL_BATCH)
      const targets = await fetchPartTargets(
        rt.sessionId,
        batch.map((n) => ({ partNumber: n, md5Base64: rt.hashes.parts[n - 1].base64 }))
      )
      await runPool(batch, MAX_PART_CONCURRENCY, async (n) => {
        if (signal.aborted) throw abortError()
        const start = (n - 1) * rt.sliceSize
        const end = n < rt.partCount ? start + rt.sliceSize : task.size
        try {
          await putPart({
            sessionId: rt.sessionId,
            partNumber: n,
            md5Base64: rt.hashes.parts[n - 1].base64,
            chunk: task.file.slice(start, end),
            target: targets.get(n),
            signal,
            onProgress: (ratio) => {
              rt.partProgress.set(n, ratio)
              syncProgress(task, rt)
            }
          })
        } catch (e) {
          // 任一分片失败：中止同批其他在途分片，快速进入失败态
          rt.partProgress.delete(n)
          if (!rt.canceled) ctl.abort()
          throw e
        }
        rt.partProgress.delete(n)
        rt.uploaded.add(n)
        syncProgress(task, rt)
      })
    }

    // 4) 提交上传（成功后服务端清除会话）
    task.status = 'committing'
    task.progress = 1
    let file
    try {
      file = await api.commitUploadSession(rt.sessionId)
    } catch (e) {
      // 会话已失效（如超过 TTL）：下次重试重新创建会话
      if (e?.code === 'UPLOAD_SESSION_NOT_FOUND') {
        rt.sessionId = ''
        rt.uploaded = new Set()
        task.doneParts = 0
      }
      throw e
    }
    finishTask(task, rt, file, { rapid: false })
  } catch (e) {
    if (rt.canceled) {
      // 用户取消：丢弃会话（服务端 2h 自动过期），保留摘要以便重试时复用
      rt.sessionId = ''
      rt.uploaded = new Set()
      rt.partProgress = new Map()
      task.doneParts = 0
      task.uploadedBytes = 0
      task.progress = 0
      if (task.status !== 'done') {
        task.status = 'canceled'
        task.error = ''
      }
    } else if (task.status !== 'done') {
      if (e?.code === 'UPLOAD_SESSION_NOT_FOUND') {
        rt.sessionId = ''
        rt.uploaded = new Set()
        rt.partProgress = new Map()
        task.doneParts = 0
      } else {
        rt.partProgress = new Map()
      }
      // 非用户取消的 AbortError 来自同批分片失败后的主动中断，不把中断本身当作原因
      task.status = 'error'
      task.error =
        isAbortError(e) || !e?.message ? '上传中断，请重试' : String(e.message)
      toast(`「${task.name}」上传失败：${task.error}`, 'danger')
    }
  } finally {
    rt.running = false
    if (rt.controller === ctl) rt.controller = null
    active.delete(task.id)
    pump()
  }
}

function finishTask(task, rt, file, { rapid }) {
  runtime.delete(task.id)
  const finalName = file?.name || task.name
  const renamed = finalName !== task.name
  task.status = 'done'
  task.progress = 1
  task.uploadedBytes = task.size
  task.rapid = !!rapid
  task.result = file || null
  task.resultName = renamed ? finalName : ''
  task.error = ''
  task.finishedAt = Date.now()
  uploadStore.completedDir = { scope: task.scope, parentId: task.parentId }
  uploadStore.completedSeq += 1
  refreshCapacity().catch(() => {})
  if (rapid) {
    toast(`「${finalName}」秒传完成`, 'ok')
  } else if (renamed) {
    toast(`同名文件已存在，「${task.name}」已保存为「${finalName}」`, 'warn')
  } else {
    toast(`「${finalName}」上传完成`, 'ok')
  }
}

/** 取消单个上传（排队中直接取消；进行中中断请求） */
export function cancelUpload(id) {
  const task = uploadStore.tasks.find((t) => t.id === id)
  if (!task) return
  if (!isTaskActive(task)) return
  if (task.status === 'queued') {
    task.status = 'canceled'
    task.progress = 0
    return
  }
  const rt = runtime.get(id)
  if (rt) {
    rt.canceled = true
    rt.controller?.abort()
  }
}

/** 重试失败 / 已取消的任务（已上传分片与会话在失败场景下会复用） */
export function retryUpload(id) {
  const task = uploadStore.tasks.find((t) => t.id === id)
  if (!task || (task.status !== 'error' && task.status !== 'canceled')) return
  task.error = ''
  task.progress = 0
  task.status = 'queued'
  pump()
}

/** 从队列移除任一项（进行中的会先取消） */
export function removeUpload(id) {
  const idx = uploadStore.tasks.findIndex((t) => t.id === id)
  if (idx < 0) return
  const task = uploadStore.tasks[idx]
  if (isTaskActive(task)) cancelUpload(id)
  uploadStore.tasks.splice(idx, 1)
  // 运行中的任务在 finally 中自行清理；已结束的直接释放
  if (!runtime.get(id)?.running) runtime.delete(id)
}

/** 清除已完成 / 失败 / 已取消的项（不影响进行中） */
export function clearFinishedUploads() {
  for (const task of [...uploadStore.tasks]) {
    if (task.status === 'done' || task.status === 'error' || task.status === 'canceled') {
      removeUpload(task.id)
    }
  }
}

/** 取消全部进行中与排队中的任务 */
export function cancelAllUploads() {
  for (const task of [...uploadStore.tasks]) {
    if (isTaskActive(task)) cancelUpload(task.id)
  }
}

/** 退出登录 / 重置时调用：取消在途任务并清空队列 */
export function resetUploadQueue() {
  for (const id of [...active]) runtime.get(id)?.controller?.abort()
  for (const rt of runtime.values()) rt.canceled = true
  uploadStore.tasks.splice(0, uploadStore.tasks.length)
  runtime.clear()
}
