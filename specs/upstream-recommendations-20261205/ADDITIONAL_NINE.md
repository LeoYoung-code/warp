# 第二批 9 项上游功能合入与验证

本地基线：`add95af1f4f6725600a18756f104ed80761cd6be`。本轮按用户选择移植以下 9 项，保留工作区原有的 macOS 光标补丁。

| 上游 PR | 本地功能 | 评估时源提交 |
| --- | --- | --- |
| [15670](https://github.com/warpdotdev/warp/pull/15670) | SSH 后台提示保持当前焦点 | `93d009adf437` |
| [16703](https://github.com/warpdotdev/warp/pull/16703) | 已打开的忽略文件自动刷新 | `2b23e3e73b27` |
| [16963](https://github.com/warpdotdev/warp/pull/16963) | Unicode 通配符按字符匹配 | `ef2f0a487801` |
| [15935](https://github.com/warpdotdev/warp/pull/15935) | 垂直分屏标签搜索自定义标题 | `225f4abbb630` |
| [16978](https://github.com/warpdotdev/warp/pull/16978) | 窄文件标签悬停显示关闭按钮 | `0bc81289085a` |
| [16686](https://github.com/warpdotdev/warp/pull/16686) | macOS 蓝牙权限说明 | `87dd73a1dbce` |
| [16773](https://github.com/warpdotdev/warp/pull/16773) | 可选紧凑横向标签 | `3b6bbb54fdec` |
| [17018](https://github.com/warpdotdev/warp/pull/17018) | Tab Config 继承新标签目录设置 | `9ff025409f66` |
| [16979](https://github.com/warpdotdev/warp/pull/16979) | Markdown 文件预览横向滚动 | `7d62934054c3` |

## 本地适配

- SSH 提示只恢复本终端原本拥有的焦点；后台提示、状态替换不切换前台分屏。
- 被仓库忽略的已打开文件使用单文件监听，保留仓库订阅和 SSH 文件后端；不取消整个仓库的忽略剪枝。
- Unicode glob 复用已有字符匹配实现，删除旧字节递归；覆盖中文和多字节字符的问号边界。
- 标签搜索分别匹配组标题和分屏名称，显示列表与键盘循环共用标题匹配条件。
- 窄文件标签复用原关闭动作、未保存确认和拖拽路径；悬停替换固定宽度图标槽。
- 紧凑横向标签默认关闭，提供中文设置和命令入口，使用已有设置持久化与主题组件。
- Tab Config 区分省略目录与显式路径：只有省略时才复用新标签目录设置及 shell/WSL 兼容检查；保留 Launch Config 既有行为。
- 本地和 SSH Markdown 预览均启用双轴滚动。表格使用固有宽度，正文继续按视口换行；保留既有切换滚动比例与异步布局版本恢复逻辑。
- 蓝牙说明通过既有 macOS plist 打包脚本写入，未增加授权请求调用。

## 验证结果

| 检查 | 结果 |
| --- | --- |
| `FRAMEWORK_OVERRIDE=dev cargo check --locked` | 通过 |
| `FRAMEWORK_OVERRIDE=dev cargo check --locked --tests -p warp -p fuzzy_match -p warp_files -p warp_editor` | 通过 |
| 上述 4 个 crate 的 `cargo test --locked --lib --no-run` | 通过 |
| 应用针对性回归，逐项独立进程 | 96 通过，0 失败 |
| `warp_editor` 完整单测 | 439 通过，0 失败 |
| `warp_files` 完整单测 | 31 通过，0 失败 |
| `fuzzy_match` 完整单测 | 34 通过，0 失败 |
| 独立测试合计 | 600 通过，0 失败，0 忽略 |
| `cargo fmt --all --check`、`git diff --check`、`bash -n script/update_plist` | 通过 |

应用回归包含真实文件预览布局、Markdown 源码与预览往返、SSH 前后台焦点、Workspace 菜单到终端模型的启动目录、配置模板与旧 Launch Config、设置持久化以及自定义标签搜索。

本机未安装 Nextest，应用测试改为逐项独立进程运行，避免全局初始化产生测试顺序依赖。两项既有 Session Config 测试补齐自身英文初始化；文件 crate 测试从其 crate 目录运行，匹配原有相对路径夹具。

宽表格回归限定 macOS，使用真实 CoreText 字体。默认测试字体返回空排版，且线程局部表格开关不会传播到 Rayon 工作线程；本轮使用局部单线程布局池保留开关覆盖，验证富表格存在、外层溢出宽度、禁用嵌套横滚、正文换行及横向动作滚动归零，没有降低原断言。

日志与逐项结果：`/tmp/warp-nine-features-20261205/`，其中 `sources.json` 记录源提交，`app-test-results.json` 记录 96 项应用结果，`verification-final.json` 记录最终源码快照和汇总。

## 验证边界与复用步骤

首轮交付为本地代码合入和构建、自动化回归。随后已运行独立 macOS ARM64 测试应用，真实验证窄标签悬停关闭和未保存确认、本地 Markdown 横向滚动、忽略文件自动刷新、Unicode 单字符查询、紧凑标签显示与持久化、目录继承与空目录回退。完整证据和未覆盖项见 [真实测试记录](REAL_TEST_REPORT.md)，当前仍未达到九项功能完整真实验收；没有运行全工作区全部测试。

真实测试另发现并修复 macOS 开发 profile 未隔离配置目录的问题，新增默认与 profile 路径验证共 11 项通过。最终 `cargo check --locked`、格式及 diff 检查通过；原有光标补丁保留。

后续移植先核对本地已有修复并拆分上游夹带改动，再执行包含测试代码的类型检查，最后编译测试程序并独立运行受影响用例。布局行为需要真实字体和实际元素布局，不能用空字形 mock 的结果代替；测试必须自行初始化语言等全局状态。
