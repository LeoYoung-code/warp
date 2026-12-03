# Zap 14 项优化：桌面实测记录

日期：2026-12-03（Asia/Shanghai）。方式：Codex“使用电脑”小窗操作原生 App，结合辅助功能状态、实时界面和本地构建日志核对。

## 本轮结论

已执行真实 App 启动、Shell 命令、历史回填、中文界面、Markdown 双向切换、文件树排序及新增文件更新。实测发现并修复 Shell 解码依赖缺失及 Markdown 切换回顶部，最终干净构建已通过小窗复测。用户本轮选择“先只测无需配置的项目”。Provider、MCP、批量读文件等工具调用的界面验收暂不开展，不能用自动化回归或替身自检替代。

发现历史排序和 Shell 外部搜索的 Cargo 开关未在默认调试构建启用：它们原来仅列入 RELEASE_FLAGS。本轮将 `history_search_ranking_v2`、`shell_widget_handoff` 加入 `app/Cargo.toml` 的默认特性，沿用既有运行时开关接线。

修正默认开关后的 App 实测又发现：Zsh fzf 路径调用了未定义的 `warp_hex_decode_string`，导致筛选词未能解码。取消搜索后原输入恢复正常；已补齐 Zsh 及同样引用该函数的 Fish 解码器，新增直接提取真实 bootstrap 函数的回归，避免测试替身掩盖缺失依赖。重启 App 后执行 `whence -w warp_hex_decode_string`，实际返回 `function`，证明新脚本已经加载；续测已完成真实 fzf 唯一匹配与中文命令完整回填，见下表。

## 构建与测试实例

- 构建命令：`FRAMEWORK_OVERRIDE=dev cargo build --locked --bin zap-oss --features gui`。
- 本机 cargo-bundle 为 x86_64，执行报 `Bad CPU type in executable`，因此直接编译并组装本地测试 bundle。
- App：`target/manual-14-ui-20261203/ZapManual14.app`；Bundle ID：`dev.zap.Manual14`。
- 为排查操作工具的窗口识别错误，将测试 bundle 和测试进程命名为 ZapManual14；普通已安装 Zap 保留。
- 最终去诊断 GUI 构建成功耗时 2 分 09 秒；复制至测试 bundle 后重新签名，`codesign --verify --deep --strict` 通过。
- 构建产物、数据 profile、签名、二进制和脚本 SHA256 以 `target/manual-14-ui-20261203/build-evidence.json` 为准。
- 当前为 dev 构建，资源从当前 checkout 加载，bootstrap 在 App 进程内缓存；脚本修改后必须重启 App，仅开新标签页不足以加载新版本。
- WARP_DATA_PROFILE 仅隔离本轮的状态数据库等目录；macOS portable settings 仍读 `~/.zap`，不能把它描述为完整配置隔离。本轮未直接改写用户 settings.toml，也未添加测试 Provider 或全局 MCP。

## 已观察到的界面结果

| 操作 | 实际观察 | 结论 |
| --- | --- | --- |
| 启动本地构建 App | zsh 完成启动，接受命令并返回提示符 | 通过 |
| 执行 ALPHA、BETA 及 FRESH 标记命令 | 输出与输入一致 | 通过 |
| Up、Up、Down | 分别回填 BETA、ALPHA、BETA | 基础路径通过；未做长期压力验收 |
| 设置导航 | 中文设置页正常；方向键进入配置和提供商页 | 基础路径通过 |
| 本机 Shell 联动前提 | 输出 `ZAP14_WIDGET=fzf-history-widget` | 已确认存在真实 fzf 绑定 |
| 修正默认开关后按 Ctrl-R | 窗口进入 `warp_run_external_ctrl_r_widget`，真实 fzf 启动，但首次报告解码函数未定义 | 已确认路由接通；发现缺失依赖并修复 |
| 在 fzf 内按 Ctrl-C | 原查询 `ZAP14_FINAL_FZF` 恢复到输入框 | 取消恢复通过 |
| 重启 App 后检查新增 helper | `warp_hex_decode_string: function` | 修复已加载 |
| 真实 fzf Ctrl-R 筛选及选择 | `ZAP14_FIX_FZF` 只命中一条测试历史，Enter 后回填完整 `printf 'ZAP14_FIX_FZF_中文\n'` | 通过 |
| 内建历史记录搜索 | 从 `actions: 历史` 进入专用搜索，逆序输入 `ALPHA ZAP14_SORT` 后命中并回填 `printf 'ZAP14_SORT_ALPHA\n'` | 多词匹配及回填通过；时间/会话权重仍以自动化回归验证 |
| 真实 fzf Ctrl-T 文件搜索 | 在 `cat ` 后启动，输入“冒号”只命中 `中文:目录/冒号:文件.txt`，选择后回填 `cat 中文:目录/冒号:文件.txt` | 中文路径及原前缀保留通过 |
| 真实 fzf Alt-C 取消 | 带草稿 `echo ZAP14_ALT_C` 启动目录选择后取消 | 原输入恢复通过 |
| 真实 fzf Alt-C 目录切换 | 查询 `^dir10$` 唯一命中，选择后提示符进入 fixtures/dir10 | 目录切换与草稿保留通过 |
| 打开代码评审 | 普通空文件正常展开；约 4.64 MB 的 untracked-large-diff.txt 自动折叠，面板完成加载且未卡住 | 基础保护表现已观察；坐标操作不可用，未展开验证提示文本 |
| 从命令面板打开 scroll-test.md，Cmd-E 双向切换 | 源码与预览均可打开，中文和代码块可显示 | 快捷键基础路径通过 |
| 源码 Find 定位 SECTION-120，保持查找栏打开直接 Cmd-E | 旧版回 SECTION-001；最终修复版预览稳定显示 117 的代码块及 SECTION-118/119，后续重排未回顶部 | 修复后通过，保留相对比例而非强求首行完全一致 |
| 从预览 Cmd-E 返回源码 | 显示 SECTION-117 至 SECTION-120 中段 | 双向位置保持通过 |
| 连续两次 Cmd-E 快速双向切换 | 最终源码仍显示 117–120 中段 | 本轮快速切换路径通过；读取前的确定性时序另由自动化覆盖 |
| 文件树初始排序 | `.dir2` 在 `.dir10` 前、`dir2` 在 `dir10` 前，`.file2.rs` 在 `.file10.rs` 前、`file2.rs` 在 `file10.rs` 前；目录、隐藏项优先 | 通过 |
| 在测试终端执行 `touch file3.rs file20.rs`，重新查看文件树 | 出现 `file2.rs`、`file3.rs`、`file10.rs`、`file20.rs` 的顺序 | 新增文件更新及自然排序通过 |

## 14 项验收范围对照

| 项 | 功能 | 桌面验收状态 |
| --- | --- | --- |
| 1 | 历史菜单防重入 | Up/Up/Down 选择回填通过，长期压力未量化 |
| 2 | 大 diff 解析前保护 | 大文件自动折叠、评审面板正常加载；展开后的提示文本受坐标操作限制未验收 |
| 3 | 签名缓存限额 | 以既有缓存边界自动化回归为证据，未宣称桌面性能量化通过 |
| 4 | 文件树 Arc/COW | 新增文件刷新通过；内部快照隔离以自动化回归验证 |
| 5 | MCP 递归整数 | 按本轮选择暂不配置 MCP，界面未测 |
| 6 | MCP 日志轮转 | 按本轮选择暂不配置 MCP，界面未测 |
| 7 | 被动建议扫描限额 | 以既有边界自动化回归为证据，未发起本轮 AI 界面验收 |
| 8 | grep 冒号路径 | 需要本机测试 Provider，按本轮选择未测；Ctrl-T 路径回填不等于 grep 工具通过 |
| 9 | 历史排序 | 内建多词逆序查询与回填通过；时间/会话/退出状态权重以自动化回归验证 |
| 10 | Shell 联动 | Zsh 真实 fzf Ctrl-R/Ctrl-T/Alt-C、中文回填、取消恢复和目录切换通过；Atuin/Fish 未测 |
| 11 | Markdown 切换滚动 | 已修复旧快照覆盖与快速切回采零；最终 App 的 Find 打开切换、返回源码及快速双向切换均保持中段 |
| 12 | 批量读文件部分成功 | 需要本机测试 Provider，按本轮选择界面未测 |
| 13 | Tooltip 减通知 | 自动化已覆盖，鼠标浮层重复操作因工具坐标错误未测 |
| 14 | 自然排序 | 初始列表和新增 file3/file20 后的顺序均通过 |

## Markdown 差异定位与自动化证据

本轮新增源码端、预览端两条实际布局回归，并扩展原 Workspace 测试为完整桥接回归：

1. `code::view::markdown_tests::local_markdown_toggle_captures_scroll_after_find_and_focus`：真实源码布局、Find 定位 120、关闭 Find 并恢复焦点，验证事件携带中段比例。
2. `notebooks::file::tests::test_loaded_markdown_restores_scroll_after_real_viewport_layout`：真实临时 Markdown、异步读取、多个真实元素布局帧，验证 0.65 比例恢复。
3. `workspace::view::tests::test_markdown_toggle_shortcut_switches_between_raw_and_rendered_panes`：真实 Workspace、PaneGroup、文件加载、快捷键、双向替换、布局、比例及焦点；另外检查非 Markdown 文件不响应切换。

上述初版三条均独立进程执行通过，完整桥接另重复一次通过，但没有覆盖较早尺寸快照晚到的顺序。测试首轮曾因前置条件不完整而失败（未打开 Find、选中了其他编辑器的 Find），补齐真实前置后通过；后续按小窗最小复现保留 Find 打开直接切换，并把夹具扩展为中文、列表和代码块混合 Markdown。

- 最终默认配置 `FRAMEWORK_OVERRIDE=dev cargo check --locked`：通过，无编译 warning，耗时 43.68 秒。
- 最终应用测试程序编译：通过，无编译 warning，耗时 2 分 19 秒。
- 最终 `FRAMEWORK_OVERRIDE=dev cargo build --locked --bin zap-oss --features gui`：通过，无编译 warning，耗时 2 分 09 秒；最终二进制不含 `ZAP_MD_SCROLL` 诊断标记。
- `python3 script/test_shell_widget_handoff.py`：6 项通过；Fish 因本机未安装跳过 1 项。覆盖真实解码、中文/换行/字面 Shell 语法、非法输入、光标前查询、空查询及 fzf 取消。
- Bash/Zsh 语法、定点 Rustfmt 和 `git diff --check`：通过。
- 最终日志：`target/manual-14-ui-20261203/logs/zap-14-markdown-final-check.log`、`zap-14-markdown-final-gui-build.log`、`zap-14-markdown-editor-tests.log`、`zap-14-markdown-final-{source,target,bridge}-test.log`。
- 此前 151 项独立回归及 Shell 入口 10 次复测见 VALIDATION.md，属于前轮证据，不等于本轮全部 App 验收通过。

滚动修复后的新鲜回归：`warp_editor` 全 crate **438 通过、0 失败**；上述源码定位、真实 FileNotebook 和完整 Workspace 桥接各 **1 通过、0 失败**。FileNotebook 在文件读取前及 FileLoaded 同步回调内严格校验目标 0.65，布局后按像素取整容差校验真实 RenderState，避免待恢复 getter 掩盖实际未恢复。新增两个 editor 回归另验证排队目标可见、最新请求优先、应用完成清除，以及恢复后的用户滚动。旧实现的 snapshot 和快速返回失败日志及最终通过日志保留在 `target/manual-14-ui-20261203/logs/`。

## 操作工具阻塞与未验收项

此前 Mac 再次锁屏的阻塞已解除，续测完成了 fzf 三种快捷键和内建历史匹配。当前坐标操作仍受下述工具错误影响；用户选择本轮只测试无需配置的项目。

解锁后键盘和原生菜单可操作，但坐标点击、滚轮持续返回 `Computer Use server error -10005: noWindowsAvailable`，另出现 ScreenCaptureKit `-3811` 捕捉流失败及一次空白画面。已尝试重连、Raise、窗口缩放、重启、独立 bundle/进程名称和重建 CUA 连接，仍无法稳定操作产品按钮；空白画面不作为通过证据。

仍需补齐：

- atuin 和 Fish 的真实交互路径（本机当前配置为 Zsh/fzf）；fzf 三种快捷键及内建历史多词匹配已通过。
- 超大 Code Review diff 的实际提示；缓存和首尾路径扫描限额的运行表现。
- 通过 App 选择 localhost 测试 Provider 后，验证 grep 冒号路径、read_files 部分失败及后续上下文持久化。
- 通过 App 注册本地 MCP 后，验证递归整数和日志轮转。
- Tooltip 重复操作的界面复核；Markdown 滚动位置已通过最终小窗复测。

本机替身只监听 `127.0.0.1:18764`；夹具和操作说明在 `target/manual-14-ui-20261203/README.md`。其既有日志含协议自检，不能当作 App 发起工具调用的证据。

## 复盘

目标是编译最新版并通过真实 App 验收；用户随后将本轮范围收敛为无需配置项目，已交付最终测试 App、实际交互结果和两处实测缺陷修复，配置相关及坐标受限项目仍明确未验收。弯路来自替身掩盖 Shell 依赖，以及初版测试未覆盖异步快照顺序；复用步骤为“核对默认开关与最终产物 → 加载真实依赖 → 混合夹具与完整窗口切换 → 旧版失败/新版通过 → 小窗再验”，按证据边界分别记账。

## 续测执行注意事项

含中文的测试命令曾被自动识别成 Agent 输入并返回现有 Provider 的 missing_api_key / 401；它不是 Shell 执行成功的证据。后续明确切到终端模式，先观察实际 stdout，再触发历史选择，避免把 Agent 对话标题误当 Shell 历史。测试输入仅为无敏感数据的本地标记。

Markdown 在诊断构建稳定复现：保持 Find 打开并定位 SECTION-120，直接 Cmd-E 后预览回 SECTION-001。临时数值日志确认 source 和 bridge 均为约 0.489；target 首次恢复后，后续富文本版本重排的旧 snapshot 把 top 重设为 12。根因是尺寸重排在目标比例恢复前采到了文首字符；新增确定性回归在旧实现中失败（目标 0.65，实际约 0.004255），保留待恢复比例的快照修复后通过。诊断日志不记录正文，临时诊断已从生产源码删除。

另用真实 FileNotebook 复现了加载完成前切回源码采到 0 的边界（目标 0.65）。修复须同时覆盖 FileNotebook 未读完、RenderState 请求刚排队尚未处理、目标版本布局完成和恢复后用户继续滚动；最终以真实 RenderState 位置而非待恢复 getter 作为恢复成功断言。

本轮不再使用的 localhost Provider 替身已按 PID 与脚本路径核验后停止；需要后续继续工具测试时，可按夹具 README 的启动命令重启。
