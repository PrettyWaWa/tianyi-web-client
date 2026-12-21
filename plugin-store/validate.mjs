#!/usr/bin/env node
// 校验 plugin-store 索引与插件入口文件（零依赖，可本地运行，也用于 CI）
// 用法：node plugin-store/validate.mjs
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.dirname(fileURLToPath(import.meta.url))
const errors = []
const ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const VERSION_RE = /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/

function fail(msg) {
  errors.push(msg)
}

let store
try {
  store = JSON.parse(fs.readFileSync(path.join(root, 'store.json'), 'utf8'))
} catch (e) {
  console.error(`无法读取 store.json：${e.message}`)
  process.exit(1)
}

if (store.schema !== 1) fail('store.json 的 schema 必须为 1')
if (!Array.isArray(store.plugins)) fail('store.json 缺少 plugins 数组')

const seen = new Set()
const required = ['id', 'name', 'version', 'description', 'author', 'entry']
for (const [i, p] of (store.plugins || []).entries()) {
  const at = `plugins[${i}]${p?.id ? `(${p.id})` : ''}`
  if (!p || typeof p !== 'object') {
    fail(`${at} 不是对象`)
    continue
  }
  for (const k of required) {
    if (typeof p[k] !== 'string' || !p[k].trim()) fail(`${at} 缺少字段 ${k}`)
  }
  if (p.id && !ID_RE.test(p.id)) fail(`${at} 的 id 格式无效`)
  if (p.id && seen.has(p.id)) fail(`${at} 的 id 重复`)
  if (p.id) seen.add(p.id)
  if (p.version && !VERSION_RE.test(p.version)) fail(`${at} 的 version 无效（示例 1.0.0）`)
  if (p.name && p.name.length > 40) fail(`${at} 的 name 超过 40 字`)
  if (p.description && p.description.length > 300) fail(`${at} 的 description 超过 300 字`)
  if (p.author && p.author.length > 60) fail(`${at} 的 author 超过 60 字`)
  if (p.homepage) {
    try {
      const u = new URL(p.homepage)
      if (u.protocol !== 'https:' && u.protocol !== 'http:') throw new Error('protocol')
    } catch {
      fail(`${at} 的 homepage 需为 http(s) URL`)
    }
  }
  if (p.tags && (!Array.isArray(p.tags) || p.tags.length > 6)) fail(`${at} 的 tags 需为不超过 6 项的数组`)
  if (!p.entry || typeof p.entry !== 'string') continue
  if (p.entry.startsWith('/') || p.entry.includes('..') || p.entry.includes('\\')) {
    fail(`${at} 的 entry 必须是商店目录内的相对路径`)
    continue
  }
  const file = path.resolve(root, p.entry)
  if (!file.startsWith(root + path.sep)) {
    fail(`${at} 的 entry 越出了 plugin-store 目录`)
    continue
  }
  if (!fs.existsSync(file)) {
    fail(`${at} 的入口文件不存在：${p.entry}`)
    continue
  }
  if (p.sha256) {
    if (!/^[0-9a-f]{64}$/.test(p.sha256)) {
      fail(`${at} 的 sha256 需为 64 位小写十六进制`)
      continue
    }
    const actual = crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex')
    if (actual !== p.sha256) fail(`${at} 的 sha256 不匹配：应为 ${actual}`)
  }
}

if (errors.length) {
  console.error(`plugin-store 校验失败（${errors.length} 项）：`)
  for (const e of errors) console.error(` - ${e}`)
  process.exit(1)
}
console.log(`plugin-store 校验通过：${(store.plugins || []).length} 个插件`)
