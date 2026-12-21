# TODO

- [ ] 发布前移除调试入口：`frontend/cogx-api/src/devtools-button.ts`（插件页面左下角无条件注入）与 `frontend/views/src/ui/devtools.ts`（宿主窗口常驻按钮）。当前保留为开发调试通道，正式上线前删除。
- [ ] DeepLink 与 CLI 待完整设计：只用于后续生态分享（合集、插件分发等），宿主内部页面跳转已全部改走消息总线，不再依赖 DeepLink；设计完成前不新增相关入口。
- [ ] Weblet 授权页黄字警告暂不做：申请 `workspace` 时显示「第三方网页可能会导致工作区内容泄露」，申请 `network` 时显示「插件脚本能读取该网站的登录状态」；当前先保留文档描述，代码暂不实现。
- [ ] `notify` / `confirm` 文本长度限制暂不做；当前只保留调用频率限制。
- [ ] 渲染进程崩溃检测与整页加载失败监听暂不做：Solo/Weblet 需要接入平台 WebView 导航/崩溃回调；Dock iframe 只能用本地服务日志与 `internal.ready` 超时兜底。系统原生提示封装 `native_prompt` 与 `dialog.native_alert` 已就绪，后续直接接入。
- [ ] CogX 工坊相关功能尚未实现（合集、工作区模板、在线源分发等），当前只实现了挂载源。
- [ ] 日志诊断包暂不做：故障弹窗中的「反馈并上传日志」后续实现（本地打包、显式触发、不带令牌），当前按钮保留但上传能力未接入。
- [ ] `.gitignore` 一键追加暂不做：新建工作区只写推荐 `.gitignore`（已有则不动），往已有文件追加条目留给后续批次。
- [ ] 分屏预设自定义比例与分界线拖动暂不做；当前只有 2 / 3 / 4 固定均分布局。
- [ ] `config` schema 的 `array` 类型与 `items` 暂不支持；当前只支持 string / number / integer / boolean 与常用关键字。
- [ ] 程序坞仅侧边一种形态，皮肤与其它停靠形态暂不做。
