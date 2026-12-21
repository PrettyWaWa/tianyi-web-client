// 增量 MD5（RFC 1321）纯 JS 实现：给浏览器端计算文件/分片 MD5 用。
// 不依赖 Web Crypto（其 digest 不支持增量，且不提供 MD5）。
// 用法：
//   const m = new Md5(); m.update(new Uint8Array(...)); m.digestHex() / m.digestBase64()
// 单个实例只能 digest 一次。

const SHIFTS = [
  7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
  5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
  4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
  6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21
]

// K[i] = floor(abs(sin(i + 1)) * 2^32)
const K = new Uint32Array(64)
for (let i = 0; i < 64; i++) K[i] = Math.floor(Math.abs(Math.sin(i + 1)) * 4294967296) >>> 0

function rotl(x, c) {
  return ((x << c) | (x >>> (32 - c))) >>> 0
}

const HEX = '0123456789abcdef'
const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'

/** Uint8Array → 小写十六进制 */
export function bytesToHex(bytes) {
  let out = ''
  for (let i = 0; i < bytes.length; i++) out += HEX[bytes[i] >> 4] + HEX[bytes[i] & 15]
  return out
}

/** Uint8Array → 标准 Base64（无换行） */
export function bytesToBase64(bytes) {
  let out = ''
  const n = bytes.length
  for (let i = 0; i < n; i += 3) {
    const b0 = bytes[i]
    const b1 = i + 1 < n ? bytes[i + 1] : 0
    const b2 = i + 2 < n ? bytes[i + 2] : 0
    out += B64[b0 >> 2]
    out += B64[((b0 & 3) << 4) | (b1 >> 4)]
    out += i + 1 < n ? B64[((b1 & 15) << 2) | (b2 >> 6)] : '='
    out += i + 2 < n ? B64[b2 & 63] : '='
  }
  return out
}

export class Md5 {
  constructor() {
    this.state = new Uint32Array([0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476])
    this.buf = new Uint8Array(64)
    this.bufLen = 0
    this.total = 0
    this._m = new Uint32Array(16)
    this._done = false
  }

  /** 追加一段字节（Uint8Array 或 ArrayBuffer） */
  update(input) {
    if (this._done) throw new Error('Md5 已 finalize，不能继续 update')
    const bytes = input instanceof Uint8Array ? input : new Uint8Array(input)
    const len = bytes.length
    this.total += len
    let off = 0
    if (this.bufLen) {
      const need = 64 - this.bufLen
      if (len < need) {
        this.buf.set(bytes, this.bufLen)
        this.bufLen += len
        return this
      }
      this.buf.set(bytes.subarray(0, need), this.bufLen)
      this._block(this.buf, 0)
      this.bufLen = 0
      off = need
    }
    while (off + 64 <= len) {
      this._block(bytes, off)
      off += 64
    }
    if (off < len) {
      this.buf.set(bytes.subarray(off), 0)
      this.bufLen = len - off
    }
    return this
  }

  _block(bytes, off) {
    const m = this._m
    for (let i = 0; i < 16; i++) {
      const j = off + i * 4
      m[i] = (bytes[j] | (bytes[j + 1] << 8) | (bytes[j + 2] << 16) | (bytes[j + 3] << 24)) >>> 0
    }
    let a = this.state[0]
    let b = this.state[1]
    let c = this.state[2]
    let d = this.state[3]
    for (let i = 0; i < 64; i++) {
      let f
      let g
      if (i < 16) {
        f = (b & c) | (~b & d)
        g = i
      } else if (i < 32) {
        f = (d & b) | (~d & c)
        g = (5 * i + 1) & 15
      } else if (i < 48) {
        f = b ^ c ^ d
        g = (3 * i + 5) & 15
      } else {
        f = c ^ (b | ~d)
        g = (7 * i) & 15
      }
      const sum = (a + f + K[i] + m[g]) | 0
      const next = (b + rotl(sum >>> 0, SHIFTS[i])) | 0
      a = d
      d = c
      c = b
      b = next
    }
    this.state[0] = (this.state[0] + a) >>> 0
    this.state[1] = (this.state[1] + b) >>> 0
    this.state[2] = (this.state[2] + c) >>> 0
    this.state[3] = (this.state[3] + d) >>> 0
  }

  /** 完成填充并返回 16 字节摘要（Uint8Array） */
  digestBytes() {
    if (this._done) throw new Error('Md5 已 finalize')
    const totalBytes = this.total
    const bits = totalBytes * 8
    // 填充：0x80 + 0x00 ... 直到长度 ≡ 56 (mod 64)，再写 8 字节小端比特长度（合计补齐到 64 的倍数）
    const r = totalBytes % 64
    const pad = new Uint8Array((r < 56 ? 64 : 128) - r)
    pad[0] = 0x80
    const view = new DataView(pad.buffer)
    const lenOff = pad.length - 8
    const lo = bits >>> 0
    const hi = Math.floor(bits / 4294967296) >>> 0
    view.setUint32(lenOff, lo, true)
    view.setUint32(lenOff + 4, hi, true)
    this.update(pad)
    this._done = true
    const out = new Uint8Array(16)
    const ov = new DataView(out.buffer)
    for (let i = 0; i < 4; i++) ov.setUint32(i * 4, this.state[i], true)
    return out
  }

  digestHex() {
    return bytesToHex(this.digestBytes())
  }

  digestBase64() {
    return bytesToBase64(this.digestBytes())
  }
}

/** 一次性计算 Uint8Array 的 MD5（小写 hex） */
export function md5Hex(input) {
  return new Md5().update(input).digestHex()
}
