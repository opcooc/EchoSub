// Minimal zh copy for the EchoSub mobile scaffold.
// The desktop app ships full zh/en/ja tables (apps/desktop/src/i18n); this file
// only carries the strings the mobile screens need today.

export const zh = {
  'app.name': 'EchoSub',

  'tab.live': '实时',
  'tab.history': '记录',
  'tab.settings': '设置',

  'common.loading': '加载中…',

  // Live
  'live.title': '实时字幕',
  'live.start': '开始字幕',
  'live.stop': '停止字幕',
  'live.status.running': '运行中',
  'live.status.idle': '未开始',
  'live.asr.chip': 'ASR · tinyasr',
  'live.mic': '麦克风（我说）',
  'live.micHint': '开启后同时生成「我方」字幕，源语言自动检测',
  'live.overlay': '悬浮字幕条',
  'live.overlayHint': '应用内预览；系统悬浮窗需授予「显示在其他应用上层」权限',
  'live.empty': '点击「开始字幕」开始监听',
  'live.speaker.their': '对方',
  'live.speaker.mine': '我方',
  'live.partial': '修订中',
  'live.final': '已定稿',
  'live.captureNote':
    '采集说明：Android 优先 AudioPlaybackCapture；会议 App 不允许捕获时需外放回采或使用麦克风。',

  // History
  'history.title': '字幕记录',
  'history.subtitle': '历史记录来自本地数据库',
  'history.searchPlaceholder': '搜索原文或译文',
  'history.empty': '还没有字幕记录',
  'history.count': '共 {count} 条',

  // Settings
  'settings.title': '设置',
  'settings.save': '保存设置',
  'settings.saved': '已保存',
  'settings.engine': '翻译引擎',
  'settings.engine.local': '本地 GGUF',
  'settings.engine.cloud': '云端 API',
  'settings.engine.activeModel': '当前模型',
  'settings.engine.asr': 'ASR 引擎：tinyasr（默认，内置）',
  'settings.engine.cloudNote':
    '云端 API Key 走系统钥匙串，不在客户端明文保存（完整配置见桌面端）。',
  'settings.model.active': '当前',
  'settings.model.setActive': '设为当前',
  'settings.model.state.not_downloaded': '未下载',
  'settings.model.state.downloaded': '已下载',
  'settings.model.state.downloading': '下载中',
  'settings.model.state.verifying': '校验中',
  'settings.model.state.paused': '已暂停',
  'settings.model.state.error': '错误',
  'settings.language': '语言',
  'settings.targetLang': '目标语言',
  'settings.sourceLang': '源语言',
  'settings.sourceLang.auto': '自动检测',
  'settings.lang.zh': '中文',
  'settings.lang.en': '英语',
  'settings.lang.ja': '日语',
  'settings.lang.ko': '韩语',
  'settings.lang.fr': '法语',
  'settings.lang.de': '德语',
  'settings.lang.es': '西班牙语',
  'settings.theme': '外观主题',
  'settings.theme.system': '跟随系统',
  'settings.theme.light': '浅色',
  'settings.theme.dark': '深色',
  'settings.permissions': '权限与诊断',
  'settings.about': '关于',
  'settings.about.desc':
    'EchoSub 实时会议字幕翻译 · 移动端（Android / iOS）配套版；桌面端（Tauri v2 + React 19 + HeroUI v3）是主目标。',
  'settings.about.version': '版本 0.1.0 · Expo SDK 58 · heroui-native 1.0.11',
  'settings.perm.record_audio': '麦克风录音（RECORD_AUDIO）',
  'settings.perm.foreground_service':
    '前台服务保活（FOREGROUND_SERVICE / FOREGROUND_SERVICE_MICROPHONE）',
  'settings.perm.post_notifications': '通知（POST_NOTIFICATIONS）',
  'settings.perm.system_alert_window': '悬浮窗（SYSTEM_ALERT_WINDOW）',
  'settings.perm.pending': '待接入原生层后在运行时逐项申请',

  // Overlay
  'overlay.preview': '悬浮字幕条预览',
  'overlay.empty': '等待字幕…',
  'overlay.close': '关闭',
  'overlay.desktopNote':
    '系统悬浮窗（SYSTEM_ALERT_WINDOW）由原生层实现；此处为应用内预览',
} as const;

export type MessageKey = keyof typeof zh;

/** Translate a key, replacing `{name}` placeholders with params. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  let text: string = zh[key];
  if (params) {
    for (const [name, value] of Object.entries(params)) {
      text = text.replace(`{${name}}`, String(value));
    }
  }
  return text;
}

/** Hook-shaped accessor (currently zh-only; no React state). */
export function useI18n(): { t: typeof t; lang: 'zh' } {
  return { t, lang: 'zh' };
}
