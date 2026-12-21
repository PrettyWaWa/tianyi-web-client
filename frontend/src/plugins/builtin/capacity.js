// 内置插件：存储容量
// 贡献：抽屉面板「容量详情」+ 设置页分组「存储空间」。
// 侧栏存储卡 / 环形指示 / header 胶囊属于 shell 本体，直接读取同一个 capacity store。
import CapacityPanel from '../../components/CapacityPanel.vue'
import CapacitySettings from '../../components/CapacitySettings.vue'

export const capacityPlugin = {
  id: 'capacity',
  name: '存储容量',
  description: '在容量详情抽屉与设置页展示完整容量明细',
  version: '1.0.0',
  // 数据库 / 圆柱线性图标
  icon: [
    'M7.5 6c0-1.1 2-2 4.5-2s4.5.9 4.5 2v12c0 1.1-2 2-4.5 2s-4.5-.9-4.5-2V6Z',
    'M7.5 6c0 1.1 2 2 4.5 2s4.5-.9 4.5-2',
    'M7.5 12c0 1.1 2 2 4.5 2s4.5-.9 4.5-2'
  ],
  builtin: true,
  defaultEnabled: true,
  activate(ctx) {
    const offPanel = ctx.registerDrawerPanel({
      id: 'capacity',
      title: '容量详情',
      component: CapacityPanel
    })
    const offSettings = ctx.registerSettingsSection({
      id: 'capacity',
      title: '存储空间',
      component: CapacitySettings
    })
    return () => {
      offPanel()
      offSettings()
    }
  }
}
