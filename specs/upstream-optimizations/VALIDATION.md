# 上游 14 项优化合入记录

2026-12-03 本地验证：`cargo check --locked` 与应用测试程序编译通过，151 项独立回归全部通过；Shell 搜索入口另连续复测 10 次通过。

范围：在本地 Zap 现有实现上移植确认的 14 项功能，保留 BYOP、SSH 文件树增量更新、原生补全及大文件保护。上游比较基线为 `upstream/master @ 6d29ad600`；不修改外部协议依赖，不提交或推送 Git。

| 序号 | 优化 | 上游提交 | 本地适配及验收重点 |
| --- | --- | --- | --- |
| 1 | 历史菜单上下键防重入 | `b231216aa` | 延后菜单操作；嵌套视图更新中上下键仍可正确选择历史 |
| 2 | 超大 diff 解析前保护 | `eaf70a6af` | 复用已有大小阈值和提示；超限文本不构建 hunks |
| 3 | 命令签名缓存限额 | `213c9b32e` | 超过 255 字节不查缓存；失败项最多 256 个，按 FIFO 淘汰；允许失败后动态注册 |
| 4 | 文件树 Arc 与写时复制 | `43828a6d6` | 快照共享映射，修改时隔离；保留 SSH 增量更新及懒加载 |
| 5 | MCP 嵌套整数参数 | `163380dc2` | 递归对象、数组、组合 Schema；小数、超范围整数等保持原值 |
| 6 | MCP 日志轮转 | `92069590d` | 活动日志 10 MiB、保留 5 份历史；保持整条日志、关闭/重连及非轮转兼容 |
| 7 | 被动建议路径扫描限额 | `fae2538e1` | 首尾总预算 100,000 字节，按 UTF-8 边界截取；中部路径有意不再扫描 |
| 8 | grep 支持冒号路径 | `fbbfc41f3` | 命令输出与解析统一使用 NUL 协议；保留 BusyBox 回退，正确处理命令错误与安全引用 |
| 9 | 历史搜索排序 | `4fa1a3c66` | 多词匹配、相关性和有界时间/会话/退出状态评分；查询时更新历史快照 |
| 10 | Shell 外部搜索联动 | `bf2364bc9`、`2120e3794`、`f2b401aed` | fzf/atuin 的 Ctrl-R、Ctrl-T、Alt-C；取消恢复、光标/中文和会话隔离；AI 搜索与自定义查询不被拦截 |
| 11 | Markdown 快捷键与滚动保持 | `24e80bea8`、`092c1dce9` | Cmd/Ctrl-E 双向切换并可统一重绑；目标版本完成布局后恢复比例；远端预览焦点跟随可见编辑器 |
| 12 | 批量读文件部分成功 | `dad79e92e`、`19512e441` | 本地及 SSH 保留成功文件，逐项记录真实失败原因；BYOP 对话持久化保留完整 JSON，失败信息经过脱敏 |
| 13 | Tooltip 无变化不通知 | `216d0efe7` 的相关部分 | 仅实际关闭时 emit/notify；重扫清理位置时同步关闭父浮层，避免残留 |
| 14 | 文件树自然排序 | `e653dc2a0` | 保留目录与隐藏项优先；数字按自然顺序排序 |

## 验证方式

- 用 `cargo check --locked` 验证默认构建配置。
- 用 `cargo test --locked -p warp --lib --no-run` 编译应用测试程序。
- 用 `cargo test --locked -p warp_editor -p repo_metadata -p warp_completer --lib --no-run` 编译相关 crate 测试程序。
- 用 `cargo test --locked -p simple_logger --lib` 验证日志轮转。
- 按新增测试和受影响模块，从测试程序列表选择对应测试，每项独立进程执行，避免现有全局初始化影响结果。
- 检查 Bash/Zsh 语法；以 stub 外部选择器执行实际 Bash/Zsh helper，验证中文结果、查询和会话回传。
- 检查定点 Rustfmt 和 `git diff --check`。

## 验证结果

| 检查 | 结果 |
| --- | --- |
| `cargo check --locked` | 通过，未出现编译警告 |
| 应用测试程序编译 | 通过 |
| 应用相关模块回归 | 104 / 104 |
| 原生补全取消及来源策略回归 | 16 / 16 |
| `simple_logger` 日志轮转及兼容 | 20 / 20 |
| `warp_completer` 缓存边界 | 6 / 6 |
| `repo_metadata` 快照及远端修改隔离 | 2 / 2 |
| `warp_editor` 滚动比例及异步布局版本 | 3 / 3 |
| 独立测试合计 | **151 通过，0 失败** |
| Shell 默认入口／AI 搜索／自定义查询稳定性 | 连续 **10 / 10**，未计入上方独立测试数 |
| Bash / Zsh 语法与定点格式、diff 空白检查 | 通过 |

构建和测试输出摘要：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 37.31s
Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 05s
simple_logger: test result: ok. 20 passed; 0 failed
相关模块独立回归汇总: 151 passed; 0 failed
Shell 入口连续复测: 10 passed; 0 failed
```

测试环境补齐本地已有的 BYOP、语言／网络／同步设置及 SSH 侧栏依赖，SSH 使用内存库。Shell 入口测试用独立 Mock 终端、明确的提示符就绪状态和锁定输入模式，避免真实 PTY 启动及输入分类的异步任务影响路由断言；Markdown 切换测试仍通过实际 Workspace、PaneGroup、焦点和快捷键处理路径验证双向替换。

## 兼容与验证边界

- 外部 `warp_multi_agent_api` 的旧 protobuf 没有逐文件失败字段：旧云端转换只保留成功文件；BYOP 和 SSH 路径保留失败原因，不伪造文件内容。
- 本机未安装 fish，未执行 fish 语法或实际选择器测试。Bash/Zsh 的 helper 测试使用模拟选择器，不能等同于真实 fzf/atuin 的完整交互验收。
- 上表为前轮源码构建和自动化回归；后续隔离测试 App 的实际验收见下方补充及 UI_TEST.md，尚未完成全部桌面验收，也未量化性能收益。

## 复盘与复用步骤

目标是完整接入 14 项并以构建和对应回归验收；本次已完成，桌面安装包人工验收仍属于后续独立验证。适配差异集中在本地协议、父子视图状态和异步测试环境，后续移植按“协议生产端 → 消费端 → 持久化 → 确定性回归”逐项核对，并在已就绪的隔离测试状态下验证入口路由。

## 2026-12-03 桌面实测补充

详细记录见 UI_TEST.md。本轮修正默认调试构建未启用历史排序和 Shell 联动的问题，将两个已有 Cargo feature 加入默认配置。实测随后发现 Zsh fzf 调用依赖的 `warp_hex_decode_string` 未定义，已补齐 Zsh/Fish 实现，并用 `script/test_shell_widget_handoff.py` 直接加载 bootstrap 中的真实函数验证调用链；6 项通过，Fish 因本机未安装跳过 1 项。

Markdown 初版三条真实布局/Workspace 回归通过后，小窗仍稳定复现回顶部。进一步诊断定位到尺寸重排的旧字符快照晚到覆盖目标比例，并在真实 FileNotebook 发现加载期快速切回采到零；已针对两处时序修复。确定性回归在旧实现中先失败、修复后通过；最终 `warp_editor` 全 crate **438 通过**，App 源码定位、真实预览恢复和 Find 保持打开的完整 Workspace 桥接各 **1 通过**。

最终检查：`FRAMEWORK_OVERRIDE=dev cargo check --locked` 通过（43.68 秒，无编译 warning），GUI 构建通过（2 分 09 秒，无编译 warning），测试 bundle 重签名及验证通过。Bash/Zsh 语法、定点 Rustfmt 与 diff 空白检查通过。最终二进制已移除临时诊断标记，哈希与构建记录见 `target/manual-14-ui-20261203/build-evidence.json`。

最终小窗复测：源码 Find 定位 SECTION-120 且保持查找栏打开，直接 Cmd-E 后预览稳定显示 117–119 中段；切回源码和连续两次快速切换后仍在 117–120 中段，未回顶部。此结果仅证明已执行路径，全部 14 项桌面验收仍未完成，未验收项不计入通过数。

用户解锁后已完成续测：小窗真实验证 Zsh/fzf Ctrl-R 中文历史回填及取消恢复、Ctrl-T 中文冒号路径回填、Alt-C 目录切换及草稿保留；内建历史多词逆序匹配、文件树初始和新增文件自然排序也通过。此前锁屏阻塞已解除。dev 资源存在进程内 bootstrap 缓存，修改脚本后必须重启 App。

用户选择本轮只测试无需配置的项目，未添加测试 Provider/MCP；grep、批量读文件和 MCP 的 App 调用保持未验收。坐标点击仍报 `noWindowsAvailable`，大 diff 提示文本和 Tooltip 重复操作未验收；已观察到约 4.64 MB 大 diff 自动折叠、评审面板正常加载。
