# 2026-12-23 上游同步验证

## 基线与评估

- 验证前 `origin/main`：`0318cf48f4bb93d440136ad86e7bb868c1622215`
- `upstream/master`：`576c20c7c7a9ae8d7d6c03fc97dadf9c68c03dc6`
- 本轮 upstream fetch 成功，未把缓存 ref 当作最新。
- 重点评估了终端窗格退出、headless/自主模式上下文收集、终端历史恢复、原生提示队列、ACP 退出竞态和 Windows 兼容修复。

## 合入项目

| 项目 | 来源 | 决定 | 本地适配 |
| --- | --- | --- | --- |
| 自主执行时保留终端窗格 | PR #17256，`576c20c7c7a9ae8d7d6c03fc97dadf9c68c03dc6` | 合入 | 当前分支架构中只移植 `Event::Exited` 的自主模式保护，避免窗口在驱动器完成清理前被关闭 |
| headless 不自动收集用户命令上下文 | PR #17202，`51c1d3a1d4bb11fa65e2ff757a02caf3cf79f070` | 合入适配 | 使用现有 `AppExecutionMode::is_autonomous()`，保持交互 Agent View 的自动上下文行为 |

## 暂缓与跳过

- PR #17203 批量恢复终端历史。当前本地 `BlockList` 与上游 `RestoreSource` 设计不同，直接 cherry-pick 发生冲突，无法证明行为等价，暂缓。
- PR #17196 原生提示队列排空。改动范围约 848 行，涉及控制器、hook 和 watchdog，且本地架构差异大，暂缓。
- PR #17218 ACP 清理和共享会话竞态。涉及多条运行状态和清理路径，范围较大，暂缓。
- PR #17215 Windows ACP 退出等待。仅 Windows 语义，当前 macOS ARM64 发布收益有限，暂缓。
- PR #17251 Typeform URL。对应设置文件已在本地移除，跳过。
- 未恢复本地已回退的 `4a52a3df2` 性能改造及等价变更。

## 验证结果

- `FRAMEWORK_OVERRIDE=dev cargo fmt --all --check`：退出 0。
- `git diff --check`：退出 0。
- `FRAMEWORK_OVERRIDE=dev cargo check --locked`：退出 0，耗时 4 分 46 秒。
- `FRAMEWORK_OVERRIDE=dev cargo test -p warp context_model --no-fail-fast`：退出 0，8 passed，0 failed，3990 filtered。
- 未启动 GUI、未截图。未进行真实 SDK/自主运行和 macOS ARM64 DMG 本机实测，发布验证以 GitHub workflow 为准。

## 最终提交

- 本轮最终提交：`71e1c69b14755bdc63925e4b2ecce0cfdc43735c`
- 推送前复核 `origin/main` 仍为 `0318cf48f4bb93d440136ad86e7bb868c1622215`
- 推送后 `origin/main` 已核对为 `71e1c69b14755bdc63925e4b2ecce0cfdc43735c`

## 复盘

本轮通过定向适配保留了两个低风险、可验证的终端行为修复。上游提交与本地架构差异较大时，整提交 cherry-pick 会引入无关大范围变更，必须回退并改为最小行为适配。发布前仍需以 workflow 的 ARM64 构建、Release 资产、Homebrew audit/install/push 结果作为最终交付证据。
