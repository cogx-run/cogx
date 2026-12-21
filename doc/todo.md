# TODO

- [ ] 发布前移除调试入口：`frontend/cogx-api/src/devtools-button.ts`（插件页面左下角无条件注入）与 `frontend/views/src/ui/devtools.ts`（宿主窗口常驻按钮）。当前保留为开发调试通道，正式上线前删除。
- [ ] DeepLink 与 CLI 待完整设计：只用于后续生态分享（合集、插件分发等），宿主内部页面跳转已全部改走消息总线，不再依赖 DeepLink；设计完成前不新增相关入口。
