Zap 2026-12-23 上游同步发布

本轮适配上游 PR #17256 和 #17202。自主执行模式下保留终端窗格，避免驱动器清理期间窗口被提前关闭。headless 运行不再把 setup/checkout 等代理命令自动收集到后续上下文，交互 Agent View 行为保持不变。

本轮验证通过 cargo check、格式检查、diff 检查及 8 个 context_model 单测。未进行 GUI 和本机 macOS ARM64 DMG 实测，发布资产与 Homebrew 校验由 workflow 完成。
