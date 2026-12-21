import { createApp } from 'vue'
import App from './App.vue'
import './styles/global.css'
import { installBuiltinPlugins, restoreInstalledPlugins } from './plugins/registry'

// 内置插件与本地已安装的商店插件须在 App 读取初始 hash 之前完成注册，
// 保证刷新 / 直达插件视图（如 #quick-note）与扩展导航项可用。
installBuiltinPlugins()
restoreInstalledPlugins()
  .catch((e) => console.warn('[plugins] 恢复已安装插件失败', e))
  .finally(() => {
    createApp(App).mount('#app')
  })
