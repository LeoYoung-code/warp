# 九项功能本地真实测试记录

日期：2026-12-05。基线：`add95af1f4f6725600a18756f104ed80761cd6be` 加当前未提交改动。

结论：已运行真实 macOS ARM64 应用并完成下表中的操作，但尚未达到九项功能完整验收。自动化通过与真实界面通过分别记录，不互相替代。

## 测试环境与新增修复

- 应用：`target/local-test/nine-real-20261205/Zap 九项真实测试.app`，bundle ID `dev.zap.NineReal20261205`。
- profile：`nine-real-20261205`；配置：`/Users/staff/.zap-nine-real-20261205`；夹具：`target/local-test/nine-real-20261205/fixtures/`。
- 发现 macOS 配置路径原本未包含开发 profile，已修复 `macos_config_dir_name()`，避免测试设置和 Tab Config 写入正式目录。默认路径 9 项及 profile 数据、配置路径各 1 项测试通过。
- GUI 构建 `FRAMEWORK_OVERRIDE=dev cargo build --locked --bin zap-oss --features gui` 通过；独立测试包 ad-hoc 签名校验通过。未执行远端服务安装。
- 原有 `delegate.rs` 的 5 行光标去重补丁保留；本轮未提交、推送或发布。

## 真实操作矩阵

| 功能 | 已观察到的真实结果 | 剩余边界 |
| --- | --- | --- |
| #16703 忽略文件刷新 | 打开 `ignored/live.md` 后外部修改，内容自动变为 `IGNORED-LIVE-UPDATED-真实文件刷新成功`；父仓库忽略目录内嵌套工作树同样自动更新 | 两个本地场景通过；SSH 文件后端未覆盖 |
| #16963 Unicode glob | `unicode/?.txt` 返回 `𠮷`、`é`、`a`、`中` 四个单字符文件；`unicode/?文.txt` 返回 `中文.txt` | `??` 被既有 UI 宽泛查询保护规则跳过，不能用其空结果判断 matcher 失败；双问号语义由自动化覆盖 |
| #16978 窄文件标签关闭 | 8 个文件形成图标宽度标签；悬停出现 X，关闭 file02 后剩 7 个；修改 file08 后关闭出现“保存更改？”及保存、不保存、取消，取消有效 | 拖拽重排未验收；未保存对话框使用 AX 文本证据，空白截图不作证据 |
| #16773 紧凑横向标签 | 中文设置入口、默认关闭、命令启用后 pill 布局、两次重启持久化均观察正常 | 拖拽与关闭/恢复普通布局未完成真实验收 |
| #17018 Tab Config 目录 | 省略目录实际输出 `INHERITED_PWD=.../demo-repo/inherited`，显式目录输出 `EXPLICIT_PWD=.../demo-repo/explicit`；显式空目录实际输出 `EMPTY_EXPLICIT_PWD=/Users/staff` | Advanced 模式设置已打开，但未把 split_pane 改为独立 split-only 路径，故新标签与拆分目录区分仍仅有自动化证据 |
| #16979 Markdown 横向滚动 | 本地 12 列表格实际拖到最右看到 `TABLE-END-12-右侧标记`；正文继续换行，`<br>` 三行、SVG、Mermaid 正常渲染；源码/预览往返保留附近顶部段落 | 远端 SSH Markdown、Mermaid 全屏缩放未验收 |
| #16686 蓝牙说明 | 独立包已写 plist key；在测试终端运行探针得到 `BLE_STATE=5`、`BLE_PROBE_CALLBACK_OK`、`BLE_PROBE_ALIVE_NO_SIGABRT`，正常结束 | 当前授权状态下通过；首次授权弹窗及拒绝路径未覆盖，未扫描或连接蓝牙设备 |
| #15670 SSH 后台焦点 | 真实 loopback SSH 连接及退出；HOME 为 `/Users/staff`；直接 SSH 初始化时切右侧分屏，右侧执行并输出 `DIRECT-SSH-FOCUS-REMAINS-RIGHT` | 没有观察到缺失远端服务的安装选择提示，不能据此宣称专门提示分支通过；带 `sleep; ssh` 的首次操作也不等价于直接 SSH 检测 |
| #15935 垂直分屏标题搜索 | 实际切到垂直分屏模式并把组名改为“九项分屏标题搜索”；普通 Cmd+1/Cmd+3 切换有 AX 结果 | 搜索框鼠标聚焦受阻，自定义标题匹配及过滤后的键盘循环未完成真实验收 |

## 响应性与工具限制

真实终端输出 1200 行，末尾观察到 `REAL-OUTPUT-01200` 和 `REAL-OUTPUT-DONE`，随后命令面板、标签/分屏切换、目录配置仍响应。本轮未复现整个应用持续卡顿；这不是长时间压力测试或性能基准通过的结论。

测试进程 PID 56282 的瞬时 CPU 读数曾为 0.1% 和 1.8%；后者在操作之后读取，不等同于空闲平均值。两份采样位于 `/tmp/warp-nine-real-20261205/idle-sample.txt`、`final-idle-sample.txt`，主线程有 AppKit 事件循环及重绘调用，不据此断言所有性能风险已排除。

CUA 鼠标多次报 `noWindowsAvailable`，专属 AX 与早期专属截图正常；用户授权的原生鼠标工具也未稳定产生可验证结果。窗口在 CGWindowList all 中存在，但系统未稳定枚举为 onscreen 窗口。原因未确定，不能归因于本轮功能。用户要求“小窗验证，不要截图”后已停止截图；AX 缩小请求返回成功，但实际 CG 窗口仍为 1280×800，因此没有把缩小成功记为验收结果。

## 构建与自动化证据

- 原功能批次：600 通过、0 失败，详见 `ADDITIONAL_NINE.md` 和 `/tmp/warp-nine-features-20261205/verification-final.json`。
- 新增 profile 路径验证：11 通过、0 失败，日志 `/tmp/warp-nine-real-20261205/paths-*.log`。
- 最终 `FRAMEWORK_OVERRIDE=dev cargo check --locked`：退出码 0，`Finished dev profile ... in 1m 20s`；日志 `cargo-check-final.log`。
- 最终 `cargo fmt --all --check`、`git diff --check`：退出码 0。
- 构建与真实结果清单：`target/local-test/nine-real-20261205/build-evidence.json`。

## 复盘与后续步骤

目标是九项功能的真实验收，实际取得了文件刷新、Unicode 单字符匹配、窄标签关闭及其余功能的部分真实证据，尚有明确缺口。弯路来自桌面窗口枚举与鼠标路由不稳定；复用流程应先验证窗口实际可见、尺寸与鼠标命中，再逐项记录断言，自动化、AX 文本与截图分别标注证据边界。

下一轮优先补齐垂直搜索、独立 split-only 目录、SSH 安装提示及远端 Markdown、标签拖拽和 Mermaid 全屏缩放，再决定是否提交发布。
