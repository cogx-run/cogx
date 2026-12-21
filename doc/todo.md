# TODO

- [ ] 发布前移除调试入口：`frontend/cogx-api/src/devtools-button.ts`（插件页面左下角无条件注入）与 `frontend/views/src/ui/devtools.ts`（宿主窗口常驻按钮）。当前保留为开发调试通道，正式上线前删除。
- [ ] DeepLink 与 CLI 待完整设计：只用于后续生态分享（合集、插件分发等），宿主内部页面跳转已全部改走消息总线，不再依赖 DeepLink；设计完成前不新增相关入口。
- [ ] Weblet 授权页黄字警告暂不做：申请 `workspace` 时显示「第三方网页可能会导致工作区内容泄露」，申请 `network` 时显示「插件脚本能读取该网站的登录状态」；当前先保留文档描述，代码暂不实现。
- [ ] `notify` / `confirm` 文本长度限制暂不做；当前只保留调用频率限制。
- [ ] 渲染进程崩溃检测与整页加载失败监听暂不做：Solo/Weblet 需要接入平台 WebView 导航/崩溃回调；Dock iframe 只能用本地服务日志与 `internal.ready` 超时兜底。系统原生提示封装 `native_prompt` 与 `dialog.native_alert` 已就绪，后续直接接入。
- [ ] CogX 工坊相关功能尚未实现（合集、工作区模板、在线源分发等），当前只实现了挂载源。
- [ ] 备份列表/一键恢复/过期清理的宿主 API 与界面待补齐；当前删除插件源码时会写入 `backups/<插件标识>/<时间戳>_<版本>/` 与 `index.json`。
