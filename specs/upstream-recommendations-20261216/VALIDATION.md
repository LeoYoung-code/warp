# Zap 上游评估及本地验证 · 2026-12-16

## 基线与范围

- 上次发布 [v2026.12.08.1241](https://github.com/LeoYoung-code/warp/releases/tag/v2026.12.08.1241) 与本轮起点 `origin/main` 都是 `dc208dfd367c8118cc30844b55e7a9388d7543c1`。本次按用户确认改用 `warpdotdev/warp` 当前默认分支 `upstream/master`，fetch 和远端均指向 `8eaa8d44e404f48bfafc0cdadd49c76ccd112eaf`。
- 共同祖先 `c325d146a`。两侧独有提交 865 / 2800，`git cherry` 在上游侧识别 71 条等价补丁。以此前记录的 `6d29ad600` 为起点复查 78 个 PR，其中 56 个在本次 master 历史中的 #17098 之后。另对更早历史按路径和故障筛查，未逐项验证全部 2800 个提交。旧记录中的源 SHA 在当前历史中不一定可达，本地 #17098 已有更严格的 DEBUG 保护，即使 patch-id 不同也不重复引入。
- 复核 `specs/upstream-optimizations/VALIDATION.md`、12 月 5 日两批记录及 12 月 8 日验证。根目录 WARP.md 已随 `af9fe4b4b` 删除，参考其上一版本与当前 AGENTS.md。CodeGraph 命中主工作树，隔离工作树用定向检索和实际源码复核。
- `git diff 4a52a3df2^ 0db59b9e7` 为空。本轮只改三处逻辑和对应测试，未恢复异步呈现、流式性能、目录加载或启动恢复改动，未增加 TerminalModel 加锁、渲染或轮询任务。无依赖、schema、鉴权和工作流变更。

## 选入的三项修复

| 来源 | 触发条件与本地适配 | 主要风险及验证 |
| --- | --- | --- |
| [#17205](https://github.com/warpdotdev/warp/pull/17205) · `c9545fcc44c46d50b46e6b615b9aca96001cfd55` | `crates/ai/src/agent/action_result/convert.rs` 成功分支仅处理 content，工具只返回 structuredContent 时模型收不到记录 ID。沿用现有文本结果追加 JSON，保留文本、图片、资源顺序及错误通路。 | rmcp 可能同时返回 JSON 文本。已有文本字节相同时不重发，未对不同排版做语义去重。convert_tests.rs 覆盖纯结构、混合、纯文本、同值及错误。 |
| [#15720](https://github.com/warpdotdev/warp/pull/15720) · `92a98662fdbd70006ebf8dfee357360d8041b38c` | [#15718](https://github.com/warpdotdev/warp/issues/15718) 的流式更新可删除最后一个块标记。空缓冲曾被当作已有纯文本块，随后读取崩溃。`crates/editor/src/content/core.rs` 的 ensure_plain_text 在长度为零时补一个标记。 | 保持非空末尾处理。markdown_tests.rs 覆盖非空→清空→再写中文，检查空时长度为 1，另跑应用文档更新和版本隔离测试。 |
| [#16520](https://github.com/warpdotdev/warp/pull/16520) · `063a7643a5e9669cbad80a0a8719ab19a7e2bbe9` | [#3624](https://github.com/warpdotdev/warp/issues/3624) 从 Dock 启动时 PATH 会使 Bash 误认实际可执行文件，影响 PS1 和 shell_path。适配本地 `app/src/terminal/local_tty/shell.rs`，保留 argv[0]，在 rcfile 固定 BASH。 | 复用本地转义函数，分别处理路径和赋值语句，以 printf 避免解释反斜杠。shell_tests.rs 执行实际生成命令，另用真实 PTY 校验 InitShell、路径、$0 和退出码。WSL 复用发行版路径，未改 MSYS2、Docker、SSH 或其他 shell 的启动逻辑。 |

## 其余候选

下表按相同的依赖和验证条件归组。各项可用 `git log 6d29ad600..8eaa8d44e --grep='(#编号)'` 定位，提交与路径清单见本轮日志。

| PR | 结论 | 理由与重新评估条件 |
| --- | --- | --- |
| #17098、#17050、#17021 | 跳过 | 已有 Bash 回调保护、密钥规则及图表缩放。沿用 12 月 5 日、8 日记录和本次提示符矩阵，避免覆盖本地兼容逻辑。 |
| #16077、#17099 | 跳过 | 关窗时解绑和共享历史过滤可防崩溃或错误分享。Zap 的 AgentDriver 无该解绑路径，共享入口为空，to_scrollback 未见生产调用。重新启用前需回归关窗、全量和分段共享。 |
| #17203、#17202 | 暂缓 | 历史批量恢复和上下文过滤依赖上游恢复来源分类。本地会补齐 CLI 子代理历史，需验证块索引、活动提示符、恢复去重和锁顺序，保持恢复及渲染策略不变。 |
| #17175、#17177 | 跳过 | 队列 Enter 提示已被上游撤销，两个提交前后树相同。 |
| #17196、#17044、#17063、#16767、#16917 | 暂缓 | 队列唤醒、等待状态和保存失败上报牵涉任务状态机。需验证取消、重试、恢复、断网后不丢消息也不重复提交，缺相同的托管运行环境。 |
| #17184、#17134 | 暂缓 | 远程 MCP 刷新请求头和启动批量解析依赖 OAuth 客户端及服务端批量接口。需验证过期续签、权限范围和旧服务降级。 |
| #17132、#17038、#17022、#17023、#17167、#17191、#17211、#17145、#17129、#17107、#17115 | 暂缓 | 推理参数、事件和消息交付依赖新版 ACP、网关字段或 Pi 驱动。Zap 的本地 Provider 路径不同，需逐协议验证握手、重连、推理和重复事件。 |
| #17061、#16904、#17210、#17168、#17026、#17051、#17146 | 暂缓 | 涉及托管 PowerShell、Claude 命令或 Windows 作业、依赖安装与时序。缺少相同驱动或目标平台验证，避免破坏多行输入和进程生命周期。 |
| #17070 | 暂缓 | 重复云对象行可能导致设置回退，修复改写持久层归并。需用隔离数据库验证重复行、冲突与同步重试，不能直接套用新版云对象模型。 |
| #17090、#17058、#17082、#16788、#17081 | 暂缓 | 依赖补丁、TLS、工具链、设置存储和跨库导出变更应分开处理。本地锁文件与上游不同，例如 quinn-proto 为 0.11.14，未见 actix-web。需另核依赖可达性、各目标编译及网络兼容性，未引入整份锁文件。 |
| #17159、#17062、#16999、#17190、#17195、#17078、#17156 | 暂缓 | 购买、邀请、凭据和受控路由改变服务契约或信任范围。需有对应服务、授权和隔离环境检验拒绝、撤销和兼容分支。 |
| #17120、#17127、#17143、#17163、#17164、#17165、#17183、#17201、#17162 | 跳过 | Factory 提交签名、归属和分支改写依赖托管发布器。Zap 通过自己的 macOS 流水线发布，不引入额外 Git 写入。 |
| #17130、#17100、#17101、#17112、#17126、#17147、#17095、#17097、#17053、#17045、#17035 | 跳过 | 预热、环境分配、镜像、云技能、长任务信号和第三方电脑控制依赖托管服务或授权，无法本地验证隔离和权限边界。 |
| #17185、#17160、#17155、#17166、#17144、#17131、#17071、#16587、#16553、#16944 | 跳过 | 上游 CI、容器、遥测、说明和构建缓存与 Zap 用户路径不匹配。Zap 已固定构建 SHA，保留现有发布工作流。 |

更早候选中，#16723 在 `app/src/terminal/cli_agent.rs` 已排除 Claude auth 和 Codex login/logout。暂缓 #15763，行尾宽字符晋级涉及本地不同的网格实现，需另验换行、占位、重建和回退。#16124 跨越解析器、签名注册及补全引擎，需兼顾 Zap 原生补全与双横线后的路径回退，暂不移植。

## 测试与构建

日志目录为 `/tmp/zap-upstream-20261216.oUt9mv/`。清单见 `upstream-files.log`、`cherry.log`、`patch-upstream.log`、`patch-local.log`，六份代码与测试文件的校验值见 `source.sha256`。

- 先在原生产代码执行七项新增 Rust 测试，三项兼容场景通过，四项复现失败，退出 101（`red.log`）。两项 MCP 分别丢失纯结构或混合结构，编辑器报缺少起始标记，Bash 报系统路径。修正后三类新增测试全部通过。
- Nextest 不可用。执行 `FRAMEWORK_OVERRIDE=dev cargo test --locked -p warp -p ai -p warp_editor --lib --features warp/integration_tests --no-run`，退出 0，耗时 2 分 14 秒（`green-build.log`）。下表仅计真实执行的行为用例，复跑不重复计数。

| 范围 | 通过 | 失败 | 忽略 | 退出码与日志 |
| --- | ---: | ---: | ---: | --- |
| warp_editor 全部库单测 | 442 | 0 | 0 | 0 · editor.log |
| ai 的 agent::action_result 转换测试 | 6 | 0 | 0 | 0 · ai-action.log |
| warp 的文档、MCP、启动参数和引导测试，逐项独立进程 | 43 | 0 | 0 | 0 · app_tests.py、app.log |
| Bash 启动 PTY 交叉检查 | 6 | 0 | 0 | 0 · pty_check.py、pty-green.log |
| 提示符钩子真实 Shell 回归 | 48 | 0 | 0 | 0 · hooks.log、shell.json |
| 相关验证合计 | 545 | 0 | 0 | 不含下方扩展检查 |

Bash 3.2.57 和 5.3.0 分别验证含空格、单引号、美元符与反斜杠的路径。PTY 夹具读取生产命令模板并重建初始化脚本，检查恰好一个 InitShell 事件、BASH 与 $0 输出以及预期退出码 7。修复前 6 项均失败（`pty-red.log`，退出 1）。Rust 测试另直接调用生产参数生成函数。Bash 5.3 从 GNU 源码包核对 SHA256 后临时编译，未全局安装。

`python3 script/test_shell_prompt_hooks.py --bash /bin/bash --bash /tmp/zap-upstream-20261216.oUt9mv/bash-5.3/bash` 覆盖 32 项 Bash 命令事件、退出码和输出，包括 DEBUG 继承、嵌套及带参回调和子 shell，另有 16 项 zsh nounset 与 conda 未设置、空串、true、false 的组合。

### 额外检查发现的既有问题

直接运行完整 ai 测试程序为 99 通过、3 失败、0 忽略，串行复跑相同（退出 101，`ai.log`、`ai-current-serial.log`）。在未修改的主工作树 `dc208dfd3` 执行 `FRAMEWORK_OVERRIDE=dev cargo test --locked -p ai --lib -- --test-threads=1`，94 通过、3 失败、0 忽略，退出 101（`ai-full-main.log`）。新增的 5 项全部通过，失败集合未变。

三个用例均在 `project_context::model::tests`，分别为 `remove_rule_recognizes_claude_md`、`upsert_rule_recognizes_claude_md` 和 `upsert_rule_case_insensitive_filename`。在 `crates/ai/src/project_context/model.rs` 中，目录扫描匹配 CLAUDE.md，但内存更新和删除仅处理 WARP.md 与 AGENTS.md。该路径与本次结果转换无关，应另行对齐读写优先级。本次未改规则、忽略测试或降低断言。

未修改 integration crate。未启动 GUI 窗口或截图，未实测 Windows、WSL、Linux 或远端模型服务。应用测试使用隔离的模型测试进程，验证范围不含交互式桌面、端到端云端调用和全平台安装。

### 最终检查与复盘

`FRAMEWORK_OVERRIDE=dev cargo check --locked` 退出 0，含等待构建锁共 6 分 19 秒（check.log）。`cargo fmt --all --check` 和 `git diff --check` 均退出 0（fmt.log、diff.log），已审查六份源文件和测试的最终差异。相关行为验证与必需检查通过，扩展测试发现的三项基线失败单列，未计入通过数。

本次目标是只移植能在 Zap 复现并验证的修复，三项都从原版故障验证到修复通过，仍未覆盖桌面与其他操作系统。旧源提交编号和当前历史有差异，按分支进度筛选会遗漏早期故障，也可能重复引入已有行为。后续继续结合实际调用路径、补丁和基线对照，发布前核对工作流源提交，发布后另验资产与 tap。
