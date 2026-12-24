# FishBone Rust — 功能对齐清单

状态图例：✅ 已实现 · 🟡 部分 · ⬜ 未开始

## 外壳

| 旧端能力 | 状态 | 备注 |
|---|---|---|
| 三栏布局 / 功能栏 / 项目栏 | ✅ | 60px 功能栏 + 252px 项目栏，语义色来自旧 CSS token |
| 自定义标题栏（macOS 交通灯、Windows 控件） | ✅ | GPUI Kit `TitleBar` + `window_options()` |
| 侧栏折叠 | 🟡 | 状态可切换；折叠后的内容布局仍按完整项目栏渲染逻辑，待对齐顶栏快捷导航 |
| 浅色 / 深色 | 🟡 | 顶部按钮可切换 + 两套完整色板；未跟随系统 |
| macOS 窗口玻璃 / vibrancy | ✅ | 根因是 gpui-component RootPlugin 用 `tokens.background` 画了不透明白底；清掉 Theme background alpha 后，`NSVisualEffectView(.sidebar)` 作为 window.contentView + 原 GPUI host 叠在上方（clear / non-opaque layer）已显示深色磨砂玻璃。topbar/一级功能栏透玻璃，二级栏 dark `#1d1d1d` / light `#fdfdfd`；内容 dark `#181818` / light `#ffffff`（取自用户色卡；Palette `secondary_bg` / `content_bg`）；截图 `ui2-home-glass.png` |
| 首页 → 调用记录（概况） | ✅ | 旧端 `CallRecordsSettings` 概况对齐：概况/明细 tabs、今天/近7天/全部、凭证下拉、刷新/清理确认、4 指标卡、按领域/按动作面积图（top3+total 图例）、可排序项目统计表（领域/动作 top4 + 分隔线 + 汇总）；数据读 `activity.sqlite` 预聚合表；明细 tab 暂为占位；截图 `ui2-calls-overview.png` |
| 首页「筛选项目」下拉菜单 | ✅ | 按钮固定在筛选行第一位（chips 前）；点击弹出 230×max320 的 Popover 列表（左侧 20px 圆角项目小图标 + 名称，右侧 ✓；选中/悬浮高亮框 28px/r6，图标上下各 4px，行距 4），可连续勾选/隐藏、菜单保持打开；有隐藏时出现「全部项目」重置；展开/选中底色 = hover 色（`control_hover_bg`）；截图 `ui2-home-project-filter.png` |
| 首页 KPI/待办/风险/进度表/刷新按钮对齐旧端 | ✅ | 2026-12-23：按 `.cockpit-*` / `.set-btn` 逐项对齐（KPI cockpit_header 浅灰底、无边框、22px 数值、r10/12×14 padding；卡片表头 cockpit_header；待办/风险行高与分隔线；补齐项目进度五列表格；刷新按钮 h28/r8/fill）；2026-12-24：今日待办、风险雷达、项目进度三张卡都迁移到公共 `widgets::TableCard::cockpit`（14px 圆角、表头/行分隔线由底座统一绘制，修复表头方角溢出）；截图 `ui2-home-aligned.png` / `ui2-home-progress.png` |
| 浅色玻璃外壳提亮 | ✅ | Palette `glass_shell_tint` light `rgba(255,255,255,.55)` 叠在 Sidebar 玻璃上；实测 topbar/fnrail 226/212 → 242；dark 保持透明；二级栏 #fdfdfd / 内容 #fff 不变 |
| 顶栏分割线对齐 | ✅ | 顶栏「折叠按钮 | 标题」分割线动态对齐二级栏/内容分割线：首页 60+120=180；项目 60+252=312（实测 360/624 @2x 一致）；折叠时回默认 |
| 菜单图标（旧版 SVG 1:1） | ✅ | 一级功能栏 7 个旧 SVG（ProjectHomeMark / ProjectGlyph / inspiration / CollectionsGlyph / DiscoveryMark / settings / logo），旧 fn-btn 尺寸/颜色；二级菜单 check / mcp-hex / code 旧 SVG；全部内嵌 `old_icons.rs`，currentColor 跟随 active/idle |
| 首页左侧一二级菜单 | ✅ | 一级 60px 功能栏；首页二级 120px（待办 / 调用 / 代码，32px / 圆角 8 / 13px，对齐老端 CockpitRail）；**二级栏与内容同处 14px 圆角 work-area 容器**（统一裁切 + 5px 右/下玻璃边 + 内容左分隔线；二级栏左上/左下显式 14px 圆角）；顶栏标题「首页」；调用记录见上行；代码暂为占位 |
| 首页新稿（头部 / 筛选 / KPI / 待办 / 风险雷达） | ✅ | 日期问候 + 大字 + 摘要 + 刷新；项目 chips 可过滤 + 展开全部；4 KPI 图标/文案/口径；今日待办两行 + tag + 天数箭头；风险雷达 4 项 + 图标色块 + 分隔线；动态数据与 UI 稿截图数字有差异 |
| 全局搜索（当前项目） | ✅ | 需求/BUG/版本/灵感/知识库文档；点击结果跳转；搜索按钮入口（W12） |
| 全局搜索 ⌘K 快捷键 | ✅ | macOS cmd-k / 其他 ctrl-k；root focus handle + key_context("Fishbone") + on_action；打开后自动聚焦输入框（W15） |
| 全局搜索 · 全部项目范围 | ✅ | 范围切换；任务/版本/灵感跨项目 + 项目名；点击切项目并打开详情；知识库文档仍当前项目（W37） |
| 控制舱（跨项目首页） | ✅ | 4 KPI（待处理/进行中/待验证/阻断发布）+ 今日待办 8 条 + 风险雷达 + 项目进度前 8；跨项目任务点击打开详情（W21） |
| 项目分类 / 排序 / 过滤 | 🟡 | 项目列表按库顺序展示；分类只做副标题 |

## 项目

| 能力 | 状态 | 备注 |
|---|---|---|
| 项目概况 · 数据 | ✅ | KPI、7 天迷你柱、新增/完成趋势、时间窗切换 |
| 项目概况 · 灵感 | ✅ | 只读列表（状态 / 标签 / 时间） |
| 项目概况 · 详情 | ✅ | 名称、简介、目录、设备、语言、Vault、时间 |
| 项目概况 · 项目记忆 | ✅ | TextView Markdown 预览 ↔ Textarea 编辑；保存写 db_projects.memory；空态引导 |
| 项目概况 · 甘特图 | ✅ | 月/季/年三档窗口；版本/需求/BUG 三类时间条；按天比例裁剪（W17） |
| 项目概况 · 代码 | ✅ | 读 db_project_repos → 本机 git：分支/最近提交/总提交、近90天提交/增删行、13×7 热力格；非 Git 目录提示；未绑定空态（W18） |
| 新建项目 | ✅ | 对话框：名称/简介/分类/目录/设备/语言/Vault → `create_project`，创建后自动选中 |
| 编辑项目 | ✅ | 详情页「编辑项目」预填并 `update_project_basics` |
| 删除项目 | ✅ | 编辑项目 → 删除项目 → 红色确认 → 事务删除 req/bug/version/build/copy/vault权限；灵感退回全局池（W26） |
| 项目图标编辑 | ✅ | 编辑项目填本地图片路径 → data URL → db_projects.icon；hash 文件名刷新 GPUI 缓存（W28）；清除图标未接 |
| .fishbone 标记写入 | ⬜ | 下一步 |
| 项目图标图片（显示） | ✅ | db_projects.icon data URL → base64 解码到临时目录 → img 渲染；项目栏/控制舱/概况 Hero（W25） |
| 项目 meta 元信息 | ⬜ | 未接 |

## 任务（需求 / BUG）

| 能力 | 状态 | 备注 |
|---|---|---|
| 需求 / BUG 列表 | ✅ | 全部从旧库读取；列：标题、状态、优先级/严重度、分类、更新时间 |
| 状态 / 优先级映射 | ✅ | 与 `src/shared/task-enums.ts` 一致 |
| 新建需求 / BUG | ✅ | 标题、描述、优先级/严重度、分类、标签；默认 P2 / major、inbox / open |
| 编辑标题 / 描述 | ✅ | 点任务行打开详情对话框保存 |
| 快速切换状态 | ✅ | 详情对话框里按枚举切换 |
| 删除任务 | ✅ | 二次确认；删需求会清灵感的 requirementId 关联 |
| 优先级 / 严重度 / 标签 / 分类编辑 | ✅ | 等级用 Select，分类 / 标签用 Input（逗号分隔） |
| 旧端任务行视觉 | ✅ | 40px 等级徽章、单行描述、chips、三档状态胶囊、4 列 |
| 任务详情 / 编辑 | ✅ | 点任务行用 `Dialog` 暂代旧端抽屉；新建 / 编辑 / 状态 / 删除已接（W1/W2） |
| 关键词搜索 | ✅ | 标题 / 描述 / 标签 / 分类 / 版本；实时过滤，计数显示 匹配 N / 共 M（W11） |
| 排序（创建 / 更新 / 标题） | ✅ | 三档 pill，可清空筛选回默认 |
| 状态筛选 | ✅ | chip 行，按当前需求/BUG 枚举；切换 tab 自动清空 |
| 分类筛选 | ✅ | 从当前列表去重生成 chip，AND 叠加；driver：已完成+功能=15 |
| 版本筛选 | ✅ | chip 行，全部版本 + 当前任务已关联版本（按版本号降序）；driver：v0.8.0=5 |
| 标签筛选 | ✅ | 通过搜索框（标题/描述/标签/分类/版本），收藏=17；独立标签 chip 未做 |
| 关联灵感筛选 | ✅ | 「关联灵感」chip，按 db_inspirations.requirementId；FishBone 命中 1 条 ✅ |
| 分页 | ⬜ | 下一步 |
| 来源 / 附件展示 | ✅ | 任务详情显示 source；attachments JSON → 图片 64px 缩略图 / 文件占位 + 名称 + 大小（只读，W31） |
| 附件新增 / 删除 | ⬜ | 只读展示 |

## 版本迭代

| 能力 | 状态 | 备注 |
|---|---|---|
| 版本列表（版本号降序） | ✅ | status pill + 日期 + 首行 notes |
| 新建版本 | ✅ | 版本号三段数字校验（可带 v）；状态/计划日期/内容介绍 |
| 编辑版本 | ✅ | 点版本行打开对话框预填；改名同步任务 version 文本快照；首次 released 自动填 releaseAt |
| 删除版本 | ✅ | 编辑版本对话框「删除版本」→ 红色确认框 → `delete_version`；解绑任务/测试包，弹窗全关 ✅ |
| 测试包 / 发布记录展示 | ✅ | `version_builds` 按 versionId 分组显示在版本行下（正式/公测/内测 pill、build 号、说明、日期） |
| 读取/创建/删除 build 的 core API | ✅ | `VersionBuild`、`version_builds`、`create_version_build`、`delete_version_build` + test |
| 新建 build 的 UI | ✅ | 版本页「新建发布记录」：版本 Select、内测/公测/正式、build 号、日期、说明；`create_version_build` |
| 三段式更新说明生成 | ⬜ | 下一步 |
| 状态 tab 筛选（全部/进行中/已发布/已废弃） | ✅ | 计数来自版本列表；driver 点 `version-status-filter-released` ✅ |

## 知识库

| 能力 | 状态 | 备注 |
|---|---|---|
| Vault 路径显示 | ✅ | 来自 `db_projects.vaultRoot` |
| Markdown 文档列表 | ✅ | 文件系统扫描，最近的在前（最多 5000 篇） |
| 阅读（Markdown 预览） | ✅ | 左列文档 + 右栏 TextView::markdown；可滚动、可选择文本；顶栏显示路径与字符数 |
| 编辑原文并保存回 Vault | ✅ | 右上「编辑」→ Textarea →「保存」写回文件，刷新大小/字符数后回预览；取消放弃 |
| 文件树（按文件夹分组 + 折叠） | ✅ | 左列按 folder 分组、计数、可折叠；打开文档自动展开所在组（W19） |
| 双链 [[…]] 跳转 | ✅ | `[[目标]]`/`[[目标|别名]]` → Markdown `#wiki:` 链接；点击匹配 title/rel_path 并打开；跳过代码块（W19） |
| 反向链接 | ✅ | 扫描其它文档 `[[…]]` 指向当前文档；顶栏下方 chip，点击打开来源；保存后重算（W24） |
| 标题导航 | ✅ | 渲染后 Markdown 提取标题生成「大纲」；持久 TextViewState + range_for_source + reveal_range 滚动定位（W29） |
| PDF / Office / HTML 预览 | ⬜ | — |

## 写入能力（W1）

| 能力 | 状态 |
|---|---|
| SQLite 写入仓库（create / update_status / update_fields / delete） | ✅ |
| 真实 schema 写入回归测试 | ✅ | core 共 13 tests（2 unit + 11 integration） |
| 新建任务对话框 → SQLite 行 → reload 后列表首行出现 | ✅ driver 验证 |
| 编辑标题 → SQLite 更新 | ✅ driver 验证 |
| 状态 → doing → 列表 pill 更新 | ✅ driver 验证 |
| 删除确认（按钮已改中文「取消 / 删除」） | ✅ driver 验证（只在 /tmp 副本） |

> 所有 driver 写入验证都在 `FISHBONE_DB=/tmp/fb-testN.sqlite` 副本上做；
> 正式库核对仍是 60 条需求，无测试数据。

### W39 交付复核

| 项目 | 结果 |
|---|---|
| 默认构建 `cargo check -p fishbone-app` | 通过（非 driver 模式）✅ |
| 代码规模 | 12,006 行（app.rs 8,439 / core 2,780 / tests 564 / 其他 223）✅ |
| 正式库快照 | FishBone 60/9/42/26，memory 0，icon 22494；全库 20 项目 / 364 需求 / 109 BUG ✅ |
| 文档 | 链接全部有效；65 张截图；HANDOFF 完整 ✅ |

### W38 最终回归

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 ✅ |
| `cargo build -p fishbone-app --features driver` | 0 warning ✅ |
| `cargo test --workspace` | **17 passed**（2 unit + 3 mcp + 12 integration）✅ |
| driver 全模块冒烟 | 任务 → 知识库（打开项目总览）→ 控制舱 → 灵感 → 收藏 → 发现 → 设置（MCP/存储/权限/发现规则/关于）→ ⌘K → 全部项目搜索「收藏」；0 个 `ok:false` ✅ |
| 测试 id 改进 | `project_subnav` 补 `test_support()`（subnav-tasks / subnav-knowledge / subnav-versions）✅ |
| 正式库守卫 | FishBone 60 需求 / 9 BUG / 42 版本 / 26 builds、memory 0、icon 22494 未变；全库 +1 项目「秘要喵」/ +1 BUG 来自旧端并行使用，无 Rust 测试写入标记 ✅ |
| 文档 | 65 张截图链接全部存在；新增 [HANDOFF.md](HANDOFF.md) ✅ |

### W37 跨项目搜索验证

| 动作 | 结果 |
|---|---|
| 全局搜索「收藏」当前项目 | `共 26 条`（任务 18）✅ |
| 切「全部项目」 | `共 36 条结果`，任务 26；结果右侧显示所属项目名（FishBone 等）✅ |
| 全部项目搜「宝库」→ 点 `global-task-911bbe8a…` | 自动切到「We造猫」并打开该需求详情（来源 知识库）✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W36 灵感内容编辑验证

| 动作 | 结果 |
|---|---|
| 点灵感卡片「编辑」 | 打开「编辑灵感」对话框，预填内容 / 来源 / 标签 / 所属项目 ✅ |
| 全选替换为「已编辑的灵感：MCP stdio + HTTP 都已验证」→ 保存 | `db_inspirations.content` 更新；卡片即时显示新内容；status/source/tags 保留 ✅ |
| 页面状态 | 未触发卡片跳转；tab 计数仍 全部13 / 存储中10 / 已采纳1 / 已放弃2 ✅ |
| driver | 0 个 `ok:false`；写入仅 `/tmp/fb-test340.sqlite` 副本 ✅ |

### W35 MCP HTTP 验证

| 动作 | 结果 |
|---|---|
| 启动 `--mcp-http 47832`（`/tmp/fb-test340.sqlite` 副本） | `FishBone MCP HTTP listening on http://127.0.0.1:47832/mcp` ✅ |
| 无 Authorization POST | `401 Unauthorized` ✅ |
| 带 mcp.json 首个 key 的 Bearer：initialize / tools/list / tools/call list_projects | `200`；serverInfo `fishbone-rust 0.1.0`；11 tools；list_projects 3657 字符（19 项目）✅ |
| `notifications/initialized` | `202 Accepted`，空 body ✅ |
| 设置 · MCP 与技能 | 新增「Rust HTTP 模式: fishbone --mcp-http [port] · Bearer（复用 mcp.json keys）」✅ |
| core tests | **17 passed**（2 unit + 3 mcp + 12 integration）✅ |

### W34 灵感操作验证

| 动作 | 结果 |
|---|---|
| 灵感页 →「新建灵感」→ 内容 / 来源 / 标签 / 默认 FishBone 项目 → 创建 | `db_inspirations` 新增：status=storage、source=「Rust 重写验证」、tags `["验证","MCP"]`、projectId=FishBone；总数 12→13 ✅ |
| 点新卡片「采纳」 | status=adopted；tab 计数 全部13 / 存储中10 / 已采纳2 / 已放弃1；未触发卡片跳转（stop_propagation）✅ |
| 再点「放弃」 | status=dropped ✅ |
| driver | 0 个 `ok:false`；写入仅在 `/tmp/fb-test340.sqlite` 副本 ✅ |

### W33 MCP 写入工具验证

| 动作 | 结果 |
|---|---|
| core mcp 测试 | create_requirement → db_requirements 新行（P0、tags）；update_task_status doing；非法状态 isError；create_bug critical；create_version 0.3.0 ✅ |
| CLI 写入（`--mcp-stdio`，`/tmp/fb-test330.sqlite` 副本） | create_requirement → `e52f8c88…` P0 inbox；update_task_status → doing；create_bug critical；create_version 0.99.0；bogus 状态 → isError ✅ |
| tools/list | 11 tools（7 只读 + 4 写入）✅ |
| core tests | **16 passed**（2 unit + 3 mcp + 11 integration）✅ |

### W32 MCP stdio 验证

| 动作 | 结果 |
|---|---|
| core 协议测试 | initialize → serverInfo `fishbone-rust 0.1.0`；tools/list = 7；通知不回复；未知方法 -32601；tools/call 返回内容 ✅ |
| CLI 冒烟（`cargo run -- --mcp-stdio`） | 5 个请求 → 5 个响应：init / tools 7 / list_projects 19 项 / get_project_context 752 字符 / list_requirements 2 条 ✅ |
| 设置 · MCP 与技能 | 新增「Rust stdio 模式: fishbone --mcp-stdio · 7 个只读 tools」并更新说明 ✅ |
| tests | core **15 passed**（2 unit + 2 mcp + 11 integration）✅ |

### W31 任务来源 / 附件展示验证

| 动作 | 结果 |
|---|---|
| 全局搜索「双向同步」→ 打开需求详情 | 显示「来源：Agent 讨论 · DeepSeek Harness」「附件（1）」✅ |
| 附件 | 图片缩略图（64px，来自 `attachments/…`）正常显示，文件名 + 515.4 KB ✅ |
| 无附件任务 | 显示「暂无附件」；来源仍显示 ✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W30 全量回归 / 收尾

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` | 通过；`cargo build -p fishbone-app --features driver` 0 warning ✅ |
| `cargo test -p fishbone-core` | 2 unit + 11 integration = **13 passed** ✅ |
| driver 全模块冒烟 | 任务 → 版本 → 知识库 → 控制舱 → 灵感 → 收藏 → 发现 → 设置 → ⌘K 全局搜索；0 个 `ok:false` ✅ |
| 正式库 | FishBone 60 需求 / 9 BUG / 42 版本 / 26 builds、memory 0、icon 22494 未变；全库项目 19→20、BUG 108→109 为旧端并行使用，无 Rust 测试写入标记 ✅ |
| 文档 | README / PARITY 清理过期表述；59 张截图链接全部存在 ✅ |

### W29 知识库标题导航验证

| 动作 | 结果 |
|---|---|
| 打开 `00 索引/项目总览.md` | 预览顶栏下出现「大纲：FishBone 项目总览 / 基本信息 / 索引」✅ |
| 打开 `02 技术/架构说明.md` | 大纲 7 项：架构说明 / 进程与分层 / 数据模型（SQLite）/ IPC 通道 / 媒体读取协议 / 关键设计取舍 / 开发约定 ✅ |
| 点 `knowledge-heading-6`（开发约定） | 预览滚动到底部，「开发约定」可见 ✅ |
| 关键修复 | reveal_range 需传 rendered 文本范围：先 `range_for_source(source_range)`，否则 `InvalidRange(0)`；标题偏移按 rendered 文本算 ✅ |
| driver | 0 个 `ok:false`；只读 ✅ |

### W28 项目图标编辑验证

| 动作 | 结果 |
|---|---|
| 概况 → 详情 → 编辑项目 → 填图标路径 `/tmp/fb-icon-test.png` → 保存 | `db_projects.icon` 变为 362294 字节 `data:image/png;base64,…` ✅ |
| 项目栏 / 概况 Hero | 新图标立即显示（临时文件 `…-<hash>.png`，避开 GPUI 图片缓存）✅ |
| 首次缓存问题 | 同名覆盖仍显示旧图标；改为内容 hash 文件名后解决 ✅ |
| driver | 0 个 `ok:false`；`cargo test -p fishbone-core` **13 tests passed** ✅ |

### W27 知识库权限 / 发现规则设置验证

| 动作 | 结果 |
|---|---|
| 设置 → 知识库权限 | 当前项目 FishBone、16 篇文档 · 5 个文件夹、当前/全库显式限制 0 条、作用范围说明；空态「当前没有显式访问限制」✅ |
| 设置 → 发现规则 | 发现缓存 12 条、GitHub 趋势（旧端缓存）、在线抓取未接入、规则管理未迁移 ✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W26 删除项目验证（`/tmp/fb-test250.sqlite` 副本）

| 动作 | 结果 |
|---|---|
| 概况 → 详情 → 编辑项目 → 删除项目 | 弹出红色警示确认框：「FishBone 及其全部需求、BUG、版本与发布记录都会被删除…灵感会保留并退回全局池」✅ |
| 确认删除 | 项目 19→18；FishBone 需求 60→0、版本 42→0、builds 26→0；4 条灵感 projectId 置空 ✅ |
| 删除后界面 | 自动切到下一个项目「用心读书」概况；顶部标题/项目栏同步 ✅ |
| core | 新增 delete_project 回归；**12 tests passed**（2 unit + 10 integration）✅ |

### W25 项目图标验证

| 动作 | 结果 |
|---|---|
| 打开应用 | 项目栏出现真实图标：用心读书、BoneUIKit、续命、漂亮书、We造猫、车本本、FishBone 等（不再是首字母）✅ |
| 概况 Hero | FishBone 56px 图标正确显示 ✅ |
| 控制舱卡片 | 38px 图标同样显示 ✅ |
| 解码路径 | `$TMPDIR/fishbone-rust-project-icons/<project-id>.png`，不写 DB ✅ |
| driver | 0 个 `ok:false` ✅ |

### W24 反向链接 + MCP / 更新设置验证

| 动作 | 结果 |
|---|---|
| 项目总览 → 点「欢迎」双链 | 打开 00 索引/欢迎.md；顶栏下出现「被 1 篇引用 [项目总览]」✅ |
| 点反向链接 chip | 返回 `00 索引/项目总览.md` ✅ |
| 设置 → MCP 与技能 | 显示 `/Users/xutaoyu/Library/Application Support/FishBone/mcp.json`、已启用、允许写入、端口 47821、端点、4 凭证（token 隐藏）✅ |
| 设置 → 更新 | 当前 0.1.0 / 旧端 v0.26.0 / 自动更新未接入 / GitHub Releases 按钮 ✅ |
| driver | 0 个 `ok:false`；只读配置，无写库 ✅ |

### W23 收藏页验证

| 动作 | 结果 |
|---|---|
| 点 `fn-collections` | 收藏页：根目录 `/Users/xutaoyu/Documents/FishBoneLib/Asset/Collect`，全部 167 / 图片 165 / 视频 2 ✅ |
| 图片网格 | 本地图片缩略图正常显示（音乐 app、IP 设定猫咪等），显示文件名、相对路径、文件夹、大小 ✅ |
| 点 `material-kind-filter-video` | 只剩 2 条视频：`lewan-2.0-4k.mp4`、`视频+1.mp4`，用视频占位图 ✅ |
| 滚到底点「下一页」 | 第 2 页加载（24 个/页，共 7 页）✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W22 发现页验证

| 动作 | 结果 |
|---|---|
| 点 `fn-discovery` | 发现页：来自本地 db_discovery 缓存 · 共 12 条；#1 codecrafters-io/build-your-own-x 570.4k★、#2 sindresorhus/awesome 556.4k★ 等 ✅ |
| 卡片数据 | title / author / lang / GitHub / description / ★ / ⑂ forks 与 cache JSON 对应 ✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W21 控制舱验证

| 动作 | 结果 |
|---|---|
| 点 `fn-cockpit` | 控制舱：19 个项目 · 326 条未完成任务；待处理 239 / 进行中 20 / 待验证 67 / 阻断发布 5 ✅ |
| 今日待办 | 8 条，按 blocker → 优先级 → 更新时间排序；首条「书源配置自定义变量删除失败并闪退」✅ |
| 点 `cockpit-todo-1ec59edf…` | 切到用心读书 + 任务清单 + 打开该 BUG 详情 ✅ |
| 风险雷达 | 5 条阻断 BUG / 313 条 >7 天未动 / 215 条需求没挂版本 / 67 条待验证 ✅ |
| 项目进度 | 前 8 项目需求 done/total 进度条：漂亮书 0/151、用心读书 68/119、FishBone 30/60… ✅ |
| driver | 0 个 `ok:false`；只读 ✅ |

### W20 全局灵感池验证

| 动作 | 结果 |
|---|---|
| 点功能栏 `fn-inspirations` | 进入「灵感」：跨项目全局灵感池 · 共 12 条；tab 全部 12 / 存储中 10 / 已采纳 1 / 已放弃 1 ✅ |
| 点 `inspiration-status-filter-adopted` | 只剩 1 条已采纳；再点全部恢复 12 条 ✅ |
| 点 `global-inspiration-card-c7046bc1…` | 跳转到所属项目（BoneAgentKit）的「灵感」页签 ✅ |
| driver | 0 个 `ok:false`；只读，无写库 ✅ |

### W19 知识库文件树 + 双链验证

| 动作 | 结果 |
|---|---|
| 打开知识库 | 左列按 5 个文件夹 + 根目录分组，显示文件夹计数（00 索引 3 / 02 技术 6 等）✅ |
| 点 `knowledge-folder-00 索引` | 文件夹折叠；再点展开 ✅ |
| 打开 `00 索引/项目总览.md` | 正文「欢迎」渲染为下划线链接；点中链接 → 右栏切到 `00 索引/欢迎.md`（328 字符）✅ |
| driver | 0 个 `ok:false`；使用 `/tmp/fb-vault-test2` Vault 副本，正式 Vault 未改 ✅ |

### W18 代码 Git 统计验证

| 动作 | 结果 |
|---|---|
| 概况 →「代码」tab | 显示 2 个绑定仓库：FishBone（folder，非 Git 提示）、desktop-client（git） |
| desktop-client 统计 | 分支 main、最近提交 2026-12-21、总提交 449；近 90 天 449 提交 / +133204 行 / -28681 行；13×7 热力格有深浅变化 ✅ |
| 非 Git 仓库 | 显示「非 Git 仓库（仅绑定目录）」并隐藏空 branch/提交信息 ✅ |
| driver | 0 个 `ok:false`；只读 git，不改库 ✅ |

### W17 甘特图验证

| 动作 | 结果 |
|---|---|
| 概况 →「甘特图」tab | 默认 2026-12-01 ~ 2027-01-01；版本行按 plannedAt→releaseAt 画出橙色条；需求/BUG 继续向下（外页滚动） ✅ |
| 点 `gantt-range-季` / `gantt-range-年` | 窗口分别切换为季度、全年，日期标头更新 ✅ |
| driver | 0 个 `ok:false` ✅ |

### W16 关联灵感筛选 + 分类管理验证

| 动作 | 结果 |
|---|---|
| 任务页点 `task-related-filter` | `匹配 1 / 共 60 条`，命中「项目概况增加「项目资料」键值卡」✅ |
| 清空筛选 | 恢复 60 条 ✅ |
| 设置 → 项目分类 → 输入「Rust 重写」→ 添加分类 | `db_project_categories` 从 3 条变 4 条（Chuanbei / Rust 重写 / TaokoPlay / iOS SDK）✅ |
| driver | 0 个 `ok:false`；只在 `/tmp/fb-test150.sqlite` 副本 ✅ |

### W15 ⌘K 快捷键验证

| 动作 | 结果 |
|---|---|
| driver `key secondary-k`（macOS 上即 cmd-k） | 进入「全局搜索」页 ✅ |
| 不点输入框直接 `type 收藏` | 输入框自动获得焦点 → 结果 `共 26 条` ✅ |
| 第一次试错 | `KeyBinding::new("secondary-k", …)` 会 panic `InvalidKeystrokeError`；已改为平台分支 `cmd-k` / `ctrl-k` ✅ |
| 首次未生效 | root 需要 `.id(...)` + `.track_focus(&focus_handle).key_context("Fishbone")` 才有 key context 生效 ✅ |

### W14 设置页验证

| 动作 | 结果 |
|---|---|
| 点左下设置齿轮 → 设置页 | 左侧 9 项分组导航 + 「通用」页（应用/版本/当前项目/界面/数据来源）；数据来源显示 `/tmp/fb-test140.sqlite` ✅ |
| 点 `settings-section-appearance` | 主题卡片 + 浅色/深色按钮，显示当前主题 ✅ |
| 点 `settings-section-storage` | DB 路径、连接状态、项目 19、当前项目 需求60 / BUG9、版本42 / build 26、文档16 ✅ |
| 点 `settings-section-about` | fishbone-rust 0.1.0、GPUI Kit 1.1 / GPUI 0.3、Non-Commercial License、仓库 ✅ |
| driver | 0 个 `ok:false`；无写库 ✅ |

### W13 项目记忆验证

| 动作 | 结果 |
|---|---|
| 概况「项目记忆」tab（空） | 显示空态引导 + 「编辑」按钮 ✅ |
| 点编辑 → 输入 `# FishBone 约定\n\n- 用中文沟通\n- 先验证再汇报` → 保存 | `db_projects.memory` 长度 31；界面回到 Markdown 渲染（标题 + 无序列表）✅ |
| 正式库 | memory 长度仍 0，未被测试写入 ✅ |

### W12 全局搜索验证

| 动作 | 结果 |
|---|---|
| 点项目栏搜索按钮 `project-search` | 进入「全局搜索」页，输入框空态 ✅ |
| 输入「收藏」 | `共 26 条结果`：任务 18 / 其余版本、灵感、文档分组（截图） ✅ |
| 点任务结果 `global-task-fce64f13…` | 切到任务清单 + 打开该需求的详情对话框 ✅ |
| driver | 0 个 `ok:false` ✅ |

### W11 版本筛选/删除 + 标签搜索验证

| 动作 | 结果 |
|---|---|
| 任务页点 `task-version-filter-0.8.0` | `匹配 5 / 共 60 条`，与 SQLite count 5 一致 ✅ |
| 搜「收藏」 | `匹配 17 / 共 60 条`（覆盖标签/标题/描述/分类/版本）✅ |
| 编辑 9.9.10 →「删除版本」→ 确认红色「删除」 | 该行 version 记录消失，版本总数 43→42；确认弹窗与编辑弹窗都关闭 ✅ |
| driver | 0 个 `ok:false`，所有写入在 `/tmp/fb-test111.sqlite` 副本 ✅ |

### W10 新建发布记录验证

| 动作 | 结果 |
|---|---|
| 版本页 →「新建发布记录」 | 对话框：所属版本 v0.26.0（默认）、类型 Select（默认内测）、Build 号 2、发布日期、更新说明 |
| 填更新说明 → 创建 | `db_version_builds` 新行：`kind=internal, buildNumber=2, releasedAt=now, notes=…` |
| reload 后 | v0.26.0 下最上面出现「内测 2 由 Rust 新建的发布记录验证 2026-12-22」✅ |
| driver | 0 个 `ok:false`；全部在 `/tmp/fb-test100.sqlite` 副本 ✅ |

### W9 版本发布记录验证

| 动作 | 结果 |
|---|---|
| 读取真实库 `db_version_builds` | 26 条 builds 成功读取（修了 INTEGER 列混存 "v0.26.0" 文本的 row.get 类型错误） |
| 版本页 | 42 个版本：全部 42 / 进行中 0 / 已发布 41 / 已废弃 1；v0.26.0 下显示「正式 v0.26.0 … 2026-12-20」|
| 点「已发布」tab | 列表过滤为 41 个版本，driver 0 个 `ok:false` ✅ |
| core tests | 9 tests passed（2 unit + 7 integration）✅ |

### W8 知识库编辑验证

> 验证用 vault 副本：`cp -R 知识库 /tmp/fb-vault-test`，DB 副本的 `vaultRoot` 指向它；
> 正式 Vault 文件未改动（`00 索引/FishBone 知识库索引.md` 仍 1573 字节）。

| 动作 | 结果 |
|---|---|
| 打开文档 →「编辑」 | 右栏变 Textarea（原文 Markdown），顶部「取消 / 保存」，char count 显示 806 ✅ |
| 全选替换为 `# EDITED…` → 保存 | `/tmp/fb-vault-test/00 索引/FishBone 知识库索引.md` 变为 30 字节；预览显示 EDITED；左列大小更新 30 B ✅ |
| driver | 0 个 `ok:false` ✅ |

### W7 版本编辑验证

| 动作 | 结果 |
|---|---|
| 版本页「新建版本」：v9.9.9 / 规划中 / 2027-01-15 / notes | `db_versions` 新增行，列表按版本号置顶，显示 43 个版本 ✅ |
| 点新版本行 → 编辑 → 版本号改 9.9.10 → 保存 | `db_versions.version = 9.9.10`，plannedAt 保留 ✅ |
| 编辑对话框把状态 Select 改为「已发布」→ 保存 | `status=released`，`releaseAt` 自动填入当前 UTC 时间 ✅ |
| `cargo test -p fishbone-core` | 8 tests passed（含版本改名 snapshot / 非法版本格式）✅ |

### W6 知识库验证

| 动作 | 结果 |
|---|---|
| 进入「知识库」 | 左列 16 篇 Markdown（标题 / 相对路径 / 大小），右栏空态 ✅ |
| 点击「项目总览」 | 右栏渲染标题、列表、引用块；顶栏显示 `00 索引/项目总览.md` 与 `197 字符` ✅ |
| driver | 0 个 `ok:false`；无写库 ✅ |

### W4 项目编辑验证

| 动作 | 结果 |
|---|---|
| 新建项目对话框填写「Rust 重写验证 / 实验室 / iOS, SDK」→ 创建 | `db_projects` 新行；界面选中新项目并进入「详情」✅ |
| 重启后从项目列表选择该项目 → 详情 → 编辑项目 → 名称改「Rust 重写验证 2」 | `db_projects.name` 已更新，其他字段保留 ✅ |
| SQLite 副本的项目数 | 20（原 19 + 1）✅ |

## 集成与其它

| 能力 | 状态 | 备注 |
|---|---|---|
| MCP stdio（7 只读 + 4 写入 tools） | ✅ | `fishbone --mcp-stdio`：initialize / ping / tools/list / tools/call；写入：create_requirement / create_bug / update_task_status / create_version（W33） |
| MCP HTTP（`/mcp`，Bearer） | ✅ | `fishbone --mcp-http [port]`：POST /mcp、Bearer 复用 mcp.json keys / FISHBONE_MCP_TOKEN、401、202 通知、JSON 响应；GUI 内开关未做（W35） |
| MCP 凭证管理 / 技能管理 / GUI 内服务开关 | ⬜ | 只读展示旧端 mcp.json；未增删凭证 |
| 灵感 · 全局池 + 状态筛选 + 标签 | ✅ | 跨项目 `all_inspirations`，全部/存储中/已采纳/已放弃 tab，卡片点跳项目灵感页（W20） |
| 灵感 · 新建 / 采纳 / 放弃 / 恢复 | ✅ | 新建灵感对话框（项目 Select / 内容 / 来源 / 标签）；卡片按钮 + stop_propagation；tab 计数刷新（W34） |
| 灵感 · 内容编辑 | ✅ | 卡片「编辑」→ 预填对话框（项目/内容/来源/标签）→ update_inspiration → 刷新（W36） |
| 灵感 · 月历视图 / 关联需求操作 | ⬜ | 下一步 |
| 发现 | 🟡 | 读 db_discovery 缓存：12 条 GitHub 趋势卡片（序号/仓库/语言/描述/★/forks），点击外部打开（W22）；在线刷新未接 |
| 收藏 | ✅ | 167 materials：缩略图网格、图片/视频 tab、24/页分页；根目录按 settings 推导（W23） |
| 设置页 | ✅ | 9 项导航全部有内容：通用 / 外观 / 存储 / 关于 / 项目分类 可交互；MCP 与技能 / 知识库权限 只读；更新 说明+链接；发现规则 缓存说明（W27） |
| 发现规则 · 编辑规则弹窗（UI 稿第 1 页） | 🟡 | 「编辑规则 / GitHub」1160×800 深色模态：侧栏、字段映射 8 行、解析结果 8 行、底部动作；tab/开关/测试/关闭可交互；字段只读、保存/JSON/验证页待后续 |
| 自动更新 / 签名 / 安装包 | ⬜ | 待做（Tauri 不参与；GPUI 自建） |
| 图表样式（HomeTrendChart 1:1） | ✅ | 调用记录和项目概况的四张图共用 `widgets::TrendChart` 与 `ChartData`，提供紧凑和标准两种面板、可选工具区、空态与图例。保留 2.2px 单调三次曲线、空心数据点、渐变面积和旧版刻度；横轴标签与网格按实际宽度排布，悬浮时显示竖虚线、实心焦点和自动换边的读数浮窗；图例可点击隐藏 / 恢复曲线，曲线/面积/点/Y 轴以可中断 180ms ease-out 过渡，隐藏后按剩余曲线重算 Y 轴 |
| 调用记录 · 概况 | ✅ | 旧端 `CallRecordsSettings` 概况：tabs、时间范围、凭证下拉、刷新/清理、4 指标卡、两张面积图、可排序项目统计表（与明细表共用 `widgets::TableCard` 表头/圆角/行分隔）；读 `activity.sqlite`；数据读取单测 5 个 |
| 调用记录 · 明细流水 | ✅ | 明细 tab 已接入 `operations` 只读分页：时间范围 / 项目 / 动作 / 凭证筛选，状态胶囊、项目头像、文档路径和动作跳转标记；明细列表使用共享 `widgets::TableCard` 的 `widgets::CallRecordTable`（统一 `Palette.table_head` 浅色 `#f7f7f7`，支持行数据、状态、footer 与 `on_open`）；成功资源记录可点击打开旧端式右侧详情抽屉；100 条加载更多、空态与错误态；预聚合统计和明细清理语义保持分离 |
| 项目代码 Git 统计 | ✅ | 概况「代码」tab：branch / 最近提交 / 90 天提交与增删行 / 热力格（W18） |

## 设计对照

- 色彩 token 来源：`../desktop-client/src/renderer/styles.css` 的 `:root` 与 `:root[data-theme='dark']`
- 重点对齐：三栏宽（60 / 252 / 46 顶栏）、hero 56px 图标、KPI 卡片 12px 圆角/28px 粗数字、
  趋势图（AreaChart 暂代 SVG 手绘：曲线 + 渐变面积 + 图例合计）、12.5–13px 正文密度。
