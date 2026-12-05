# 推荐上游功能适配与本地验收

最初适配基线：`4a52a3df27922927c105637b4c4eecc7a941c27c`。用户于 2026-12-05 要求合入推荐项并本地测试，随后要求完整撤销该性能优化提交，已生成撤销提交 `0db59b9e767e60125ed94572a26fb0dc5c531eb7`。本次提交和 macOS arm64 发布使用回退后重新构建、回归的工作区，保留下述推荐功能；既有发布配置一并提交，Homebrew 限定 arm64。

| 项目 | 上游参考 | 本地适配 |
| --- | --- | --- |
| 图片与 Mermaid 缩放、滚动 | warpdotdev/warp#17021 | 复用主题按钮与双轴滚动；适配本地图片加载参数，重开或切图重置；默认 Cargo 特性启用 |
| TUI 内 Cmd 文件路径链接 | #16879、#16878 点击去重部分 | 保留远端路径校验；未移植依赖缺失的完整 OSC 8 网格链路 |
| Provider 请求头会话变量 | zerx-lab/zap-warp#344 | 精确展开 `{conversationId}`；普通及流式一次性请求均传递自定义 Header；无会话时省略依赖变量的整行 |
| Worktrees 工具面板 | warpdotdev/warp#16927 | 仓库分组、列表、活动状态、标签复用、新标签、手动添加和创建；保留 SSH 与 Skill 侧栏；不包含自动清理策略 |
| 并排 diff 与换行 | #16724、#16735 | 同一套对齐实现，双侧查找、评论、撤销和设置入口；保留已有大 diff 保护、Arc 共享、分批布局与超长行截断 |
| 补全过滤保留路径 | #17017 | 保留 replacement 与文件类型，覆盖真实菜单过滤路径 |
| 分屏拖拽 | #16519 | 使用拖拽起点锚点，保留键盘调整路径；覆盖同帧多个拖拽事件 |
| Kitty Escape | #17031 | 注册的 Escape 绑定使用当前屏幕的协议编码；保留浮层关闭优先级 |
| 失效订阅与观察清理 | #13025 | 实体释放后清理存活源上的回调记录，保留应用级订阅 |
| Review 重载状态复用 | #16976 | 保留兼容编辑器、折叠状态和滚动；保护未保存文本 |
| Markdown 换行 | #16972 | 普通段落 `<br>` 换行并保留样式；表格内降级为空格，代码跨度保持原文 |
| 新版 API Key 脱敏规则 | #17050 | 适配本地终端模型规则；仅升级名称和旧表达式完全一致的推荐项，保留自定义和已删除项 |

## 本地测试应用

- 应用：`target/local-test/upstream-features-20261205/Zap 上游功能测试.app`
- Bundle ID：`dev.zap.UpstreamFeatures20261205`
- 数据配置：`WARP_DATA_PROFILE=upstream-features-20261205`
- 本地夹具：`target/local-test/upstream-features-20261205/fixtures/demo-repo`，包含两个工作树、待评审的 Rust 变更及 Markdown/图表。
- 正式 `/Applications/Zap.app` 未替换；未复制正式用户数据库或 Provider 凭据。

## 验证记录

实时构建与测试日志位于 `/tmp/warp-feature-implement-20261205/`；最终命令、结果和源码/二进制哈希在测试应用目录的 `build-evidence.json` 中记录。

最终 `cargo check --locked` 通过（40.19 秒）；`FRAMEWORK_OVERRIDE=dev CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked --bin zap-oss --features gui` 通过（2 分 03 秒）。`cargo fmt --all --check` 与 `git diff --check` 通过。

| 验证范围 | 通过 | 日志 |
| --- | ---: | --- |
| 编辑器完整单测 | 439 | `/tmp/warp-review-crates-tests.log` |
| Markdown 解析器完整单测 | 137 | 同上 |
| UI 核心完整单测 | 268 | `core-tests.log`，另有 7 项既有忽略 |
| Lightbox 缩放与滚动状态 | 4 | `lightbox-tests-fixed.log` |
| 应用针对性回归 | 260 | `app-tests-delivery.log` |
| 真实补全过滤路径回归 | 1 | `completer-tests-green.log` |
| 并排 diff 真实布局集成回归 | 1 | `integration-tests.log` |
| 合计（去重） | 1110 | 0 失败，7 忽略 |

应用回归包含真实 Workspace/LeftPanel 工作树接线和中文“并排”命令搜索，未重复累计其先前独立运行结果。补全用内嵌 docker-compose 签名和实际注册的 YAML 过滤器验证路径、类型和非匹配文件排除；撤回生产修复时失败、恢复后通过，日志为 `completer-tests-red.log` 和 `completer-tests-green.log`。

用户已解锁 Mac。已通过独立测试应用实际观察：工作树面板显示 demo-repo 下的 main 和 feature/visual-fixture；Review 显示左右并排差异、中文长行换行及留白对齐；README 预览中的三行 `<br>`、Mermaid 和 SVG 图片正常；终端输出 `ZAP_FEATURE_SMOKE_OK`。最终 GUI 重新构建后已替换测试 bundle、重新签名并启动，中文“并排”搜索可见“禁用并排差异布局”命令。

鼠标工具持续返回 `noWindowsAvailable`，因此未将图表点击、缩放按钮、鼠标滚动或工作树鼠标跳转计为界面验收通过；Lightbox 的缩放、居中、双轴滚动状态由自动化测试覆盖。初次验收出现旧帧及灰帧，随后确认来自 `4a52a3df2` 的 Metal 呈现回归，不能归因于截图工具；该提交现已完整撤销。

更新测试包时曾原地覆盖仍被终端子进程映射的旧二进制，触发签名无效及启动异常。已改为停止测试进程、写入新文件后原子替换、重新签名，最终签名校验及启动成功；未修改正式应用。后续更新本地测试包应沿用新文件替换流程，避免覆盖运行中的可执行文件。

## 回退后发布前验证

用户选择完整撤销性能提交，最终渲染恢复此前同步呈现实现，未保留其中的异步渲染、流式解析、目录加载与启动恢复优化。撤销提交的 Git 树与该性能提交的父版本完全一致，其余推荐功能工作区改动独立保留。

回退后 `cargo check --locked`、格式检查和 diff 检查通过；仓库元数据 52 项、AI/CLI 子代理等应用回归 80 项通过，另有 3 项既有忽略；新增功能针对性回归 41 项全部通过。以上日志位于 `/tmp/warp-revert-4a52a3df2-{check,repo-tests,app-tests,feature-smoke-tests}.log`，不与上文历史验证重复累计。

回退后 GUI 重新编译通过（2 分 04 秒），日志 `/tmp/warp-revert-4a52a3df2-gui-build.log`；独立测试包已更新、签名并打开，Mach-O UUID 与新构建产物一致。简单桌面回归观察到终端输出 `ZAP_REVERT_SMOKE_OK`、两个工作树标签往返切换、中文命令搜索、并排差异及换行留白对齐、Markdown 三行换行、Mermaid/SVG 预览正常，无需额外缩放窗口触发刷新。本轮结果不代表全部负载下的性能验收。

测试包保持独立数据配置 `WARP_DATA_PROFILE=upstream-features-20261205`；本机正式应用未替换。构建与回归证据位于测试目录的 `build-evidence.json`，鼠标交互未验收项沿用上文说明。

## 复用步骤

先确认本地能力和上游前置依赖，再按互不重叠模块移植，补默认功能开关及真实调用链回归，最终使用同一源码生成隔离测试应用。构建通过、自动化回归通过和可见界面验收分别记录，避免把启动进程或替身结果当作完整用户流程通过。
