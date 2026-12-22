// 内置插件：音乐服务器（Emby 兼容接口）
// 贡献：设置页分组「音乐服务器（Emby）」。
// 管理面板组件内自行调用 /api/music/* 管理接口与现有 /api/files 目录浏览接口。
import MusicServerSettings from '../../components/MusicServerSettings.vue'

export const musicServerPlugin = {
  id: 'music-server',
  name: '音乐服务器',
  description: '把云盘音乐目录通过 Emby 兼容接口提供给手机/播放器 App，音频直连云盘',
  version: '1.0.0',
  // 音符线性图标：双符杆 + 两个符头（纯 path，stroke 渲染）
  icon: [
    'M9 18V5l12-2v13',
    'M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0',
    'M15 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0'
  ],
  builtin: true,
  defaultEnabled: true,
  activate(ctx) {
    const offSettings = ctx.registerSettingsSection({
      id: 'music-server',
      title: '音乐服务器（Emby）',
      component: MusicServerSettings
    })
    return () => {
      offSettings()
    }
  }
}
