// 内置插件：音乐服务器（Emby 兼容接口）
// 贡献：侧栏「音乐播放器」入口 + #music 专属页（曲库浏览/在线试听）+ 设置页分组。
// 管理面板组件内自行调用 /api/music/* 管理接口与现有 /api/files 目录浏览接口。
import MusicServerSettings from '../../components/MusicServerSettings.vue'
import MusicPlayerView from '../../components/MusicPlayerView.vue'

// 音符线性图标：双符杆 + 两个符头（纯 path，stroke 渲染）
const MUSIC_ICON = [
  'M9 18V5l12-2v13',
  'M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0',
  'M15 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0'
]

export const musicServerPlugin = {
  id: 'music-server',
  name: '音乐服务器',
  description: '把云盘音乐目录通过 Emby 兼容接口提供给手机/播放器 App，音频直连云盘',
  version: '1.0.0',
  icon: MUSIC_ICON,
  builtin: true,
  defaultEnabled: true,
  activate(ctx) {
    const offNav = ctx.registerNav({
      key: 'music',
      label: '音乐播放器',
      icon: MUSIC_ICON
    })
    const offView = ctx.registerView({
      key: 'music',
      title: '音乐播放器',
      component: MusicPlayerView
    })
    const offSettings = ctx.registerSettingsSection({
      id: 'music-server',
      title: '音乐服务器（Emby）',
      component: MusicServerSettings
    })
    return () => {
      offNav()
      offView()
      offSettings()
    }
  }
}
