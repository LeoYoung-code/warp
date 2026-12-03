# Zap 14 项优化：桌面实测记录

日期：2026-12-03。方式：Codex“使用电脑”小窗操作原生 App，以实时界面和辅助功能状态核对结果。

## 构建与测试实例

- 当前工作区直接编译：`FRAMEWORK_OVERRIDE=dev cargo build --locked --bin zap-oss --features gui`。
- 构建输出：`Finished dev profile ... in 3m 05s`。
- 本机 `cargo-bundle` 为 x86_64，执行报 `Bad CPU type in executable`；采用直接编译并组装本地测试 bundle。
- App：`target/manual-14-ui-20261203/Zap 十四项实测.app`。
- Bundle ID：`dev.zap.Manual14`；数据 profile：`manual14-20261203`。
- 已核对实际隔离状态目录：`~/Library/Application Support/dev.zap.Manual14-manual14-20261203`。
- 本地签名及 `codesign --verify --deep --strict` 通过。
- 当前签名后二进制 SHA256：`6738ca4807c76f2e0036ff0cd8e1108812c676d04cb2905b071ef8249ff45826`。

## 已观察到的界面结果

| 操作 | 界面证据 | 结论 |
| --- | --- | --- |
| 通过使用电脑打开刚编译的测试 App | 窗口属于“Zap 十四项实测”，zsh 从启动状态进入命令输入 | 通过 |
| 输入并执行 `printf 'ZAP14_HISTORY_ALPHA\n'` | 终端显示 `ZAP14_HISTORY_ALPHA` 并返回提示符 | 通过 |
| 输入并执行 `printf 'ZAP14_HISTORY_BETA\n'` | 终端显示 `ZAP14_HISTORY_BETA` 并返回提示符 | 通过 |
| 空输入按 Up | 当前输入回填上一条 BETA 命令 | 已观察到回填；尚未完成菜单压力与全部方向验收 |

## 当前阻塞

继续按 Up 时，“使用电脑”工具返回：`The Mac is locked and automatic unlock could not unlock it.` 已请求用户手动解锁。此时桌面操作暂停，未把后续项目标记为通过。

## 后续待验收

1. 历史菜单连续上下切换、排序与取消恢复。
2. fzf/atuin 的 Ctrl-R、Ctrl-T、Alt-C；AI 搜索入口不被误拦截。
3. 文件树自然排序与增删改更新；Markdown 快捷键、滚动及焦点。
4. 超大 Code Review diff 提示和长输入／输出保护的界面响应。
5. 用仅监听 localhost 的测试 Provider 与 MCP 替身，通过 App 发起嵌套整数、日志轮转、冒号路径 grep、批量读文件与后续对话持久化验证。
6. Tooltip 打开、关闭、重扫与重复操作。

替身自检与已有 151 项自动化回归不等同于桌面实测。测试夹具及协议说明位于 `target/manual-14-ui-20261203/README.md`；后续以 UI 发起操作之后新产生的日志作为证据。
