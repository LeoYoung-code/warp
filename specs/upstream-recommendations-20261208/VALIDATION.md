# 五项上游修复适配与验证

日期：2026-12-08。适配基线：`9acade5616beb4a976eecdcc65ba95854491b613`。范围为本轮评估首表的五项修复。

| 上游 PR | 源提交 | 本地行为 |
| --- | --- | --- |
| [17083](https://github.com/warpdotdev/warp/pull/17083) | `ebbc125e5ccd` | 尊重用户 PS1 时保留 conda 前缀配置，提示模式往返切换恢复用户原值或未设置状态 |
| [17098](https://github.com/warpdotdev/warp/pull/17098) | `25988e4e9b18` | 提示符尾部回调不消耗下一条 Bash 命令的 preexec 标记 |
| [16973](https://github.com/warpdotdev/warp/pull/16973) | `68a788698d1c` | 仓库元数据失效时清除过期分支和差异提示，以及分支菜单缓存 |
| [16988](https://github.com/warpdotdev/warp/pull/16988) | `2465f7d75796` | 转换为代码块时清除全部字重样式 |
| [16880](https://github.com/warpdotdev/warp/pull/16880) | `86fc8cc0bcc3` | 默认背景占比超过 5% 时不再用 diff 高亮推断 CLI Agent 底栏背景 |

## 本地适配

- conda 配置保留未设置、空字符串、显式 true/false 的区别，兼容 zsh nounset；两种实际提示模式切换函数使用同一配置恢复路径。
- Bash 先识别提示符命令，再消耗用户命令标记；开启 DEBUG 继承时额外识别调用栈中的提示符函数、嵌套函数及带参数回调。上游最小补丁在严格矩阵中仍有 12/32 场景产生伪 preexec，本地补充保护后全部通过。
- 本地只有分支和差异两类对应 Git chip，不引入上游专有枚举。元数据丢失时取消未完成的分支菜单生成任务并清空缓存；仓库恢复后仍接受后续更新。已删除的 `.git` 路径使用原路径回退，保留工作树及共享 refs 的既有事件路由。
- 去除全部样式时遍历所有字重；单字重匹配保留原有语义。默认背景阈值复用现有采样锁，未增加终端模型锁。

## 验证结果

| 验证 | 结果 |
| --- | --- |
| 编辑器完整单测 | 441 通过，0 失败 |
| 仓库元数据完整单测 | 53 通过，0 失败，3 项既有忽略 |
| 应用 CurrentPrompt、AltScreen 等针对性回归，逐项独立进程 | 28 通过，0 失败 |
| 真实 zsh / Bash 提示符回归 | 48 通过，0 失败 |
| 合计 | 570 通过，0 失败，3 项既有忽略 |
| 最终应用、编辑器、仓库元数据测试程序编译，启用应用 integration_tests | 通过，2 分 44 秒 |
| 默认 `cargo check --locked` | 通过，3 分 02 秒 |
| 集成测试 crate 全目标编译检查 | 通过，2 分 36 秒 |
| `cargo fmt --all --check`、`git diff --check` | 通过 |

Shell 回归包含 conda 的 16 种配置组合，以及 Bash 3.2/5.3、默认/继承 DEBUG、四种尾部回调、普通命令/纯子 shell 的 32 种组合，精确检查 preexec 事件、退出码和输出顺序。Bash 5.3 由官方源码临时编译到证据目录，没有全局安装。

可复用命令：

```sh
python3 script/test_shell_prompt_hooks.py --bash /bin/bash --bash /path/to/bash-5.3
FRAMEWORK_OVERRIDE=dev cargo test --locked --lib --no-run -p warp -p repo_metadata -p warp_editor --features warp/integration_tests
FRAMEWORK_OVERRIDE=dev cargo check --locked
FRAMEWORK_OVERRIDE=dev cargo check --locked -p integration --all-targets
cargo fmt --all --check
git diff --check
```

本机未安装 Nextest，应用测试使用编译生成的测试程序逐项独立运行，避免全局初始化互相影响。三项既有忽略为 CODE-1492、CODE-1071、CODE-1748，没有新增忽略或降低断言。

新增四个 zsh 集成用例已在手动 runner 和自动测试列表注册，另扩展已有 Bash PROMPT_COMMAND 数组用例。本地保持 HOME 和正式用户配置，真实 Shell 使用独立 PTY；GUI 集成框架只做编译检查，未把桌面交互计为验收通过。

日志、逐项结果和源码证据位于 `/tmp/warp-five-fixes-20261208/`，包括 `regression-results.json`、`repo-tests.log`、Shell 的红绿矩阵，以及 `editor-footer/HANDOFF.md`。

## 既有问题跟进

新增混合字重测试发现相邻 Bold/Black/Light 区段的样式摘要存在既有边界：仅清除 Bold 时后续 Black 也会被视为 Normal。同一夹具在基线原 `buffer.rs` 上实跑也失败，临时替换的文件已恢复并核对哈希。本批不扩展修改样式摘要；后续应单独检查 `StyleSummary` 权重归并，并以相邻多区段回归验证修复。该夹具与基线失败日志已保存在 `editor-footer/`。

## 复盘

目标是合入五项有明确本地缺口的修复并验证后发布；本地行为回归已覆盖修复及兼容边界。首轮粗粒度 Shell 输出断言漏掉了伪 preexec，改用精确事件红绿矩阵后发现并修正；以后提示符修复应同时检查命令事件、退出码和输出，跨版本及 DEBUG 继承验证。
