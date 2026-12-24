# fishbone-rust

FishBone 的 Rust 原生重写：**GPUI Kit 1.1 / GPUI 0.3 + 纯 Rust 核心**。与 Electron 旧端
（`../desktop-client`）并存，读取**同一个 SQLite 数据库**，UI 与交互以旧端为对照基准。

> 状态：**macOS 原生玻璃模糊背景已接入 · UI 稿第 1 页已对齐** · 交付说明见 [docs/HANDOFF.md](docs/HANDOFF.md)

## 运行

```sh
# 需要 Rust 1.100+（GPUI Kit 1.1 要求）
cd fishbone-rust
cargo run -p fishbone-app

# 默认读取旧端的数据库：
#   macOS   ~/Library/Application Support/FishBone/fishbone.sqlite
#   Windows %APPDATA%\FishBone\fishbone.sqlite
#   Linux   ~/.config/FishBone/fishbone.sqlite
# 可用 FISHBONE_DB=/path/to/fishbone.sqlite 覆盖。
```

`cargo test -p fishbone-core` 跑核心数据层单测（含 schema 级写入回归 11 条）；
`cargo run -p fishbone-app --features driver` 可启用 GPUI Kit 的自动化驱动（截图/点击，调试用）。

写入开发提示：新端与旧 Electron 共用同一个 `fishbone.sqlite`。做写入验证时先
`sqlite3 "$DB" ".backup /tmp/fb-test.sqlite"` 复制一份，再 `FISHBONE_DB=/tmp/fb-test.sqlite cargo run ...`，
不要拿正式库当测试数据。

## MCP（stdio / HTTP）

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"cli","version":"0"}}}' \
  | FISHBONE_DB=/tmp/fb-test.sqlite cargo run -q -p fishbone-app -- --mcp-stdio
```

11 个工具：只读 7 个（`list_projects`、`get_project_context`、`list_requirements`、`list_bugs`、`list_versions`、
`list_documents`、`read_document`）+ 写入 4 个（`create_requirement`、`create_bug`、`update_task_status`、`create_version`）。

### MCP HTTP（streamable HTTP + Bearer）

```sh
# 旧 Electron 正在运行时会占用 47821，可改用其他端口
FISHBONE_DB=/tmp/fb-test.sqlite ./target/debug/fishbone --mcp-http 47822
# POST http://127.0.0.1:47822/mcp
# Authorization: Bearer <mcp.json http.keys[].token 或 FISHBONE_MCP_TOKEN>
```

无 / 错 token → `401`；`notifications/initialized` → `202` 空 body；正常请求 → `200 application/json`。
GUI 内启动/停止服务、凭证增删与技能管理尚未迁移。

## 窗口玻璃背景（macOS，Sidebar 材质）— 已跑通

最终效果对齐纯 AppKit 对照测试的第三种：`NSVisualEffectView(.sidebar)` 的深色磨砂玻璃。

**根因**：`gpui-component` 的 RootPlugin 在每次 render 时给 Root 外层套了 `bg(cx.theme().tokens.background)`（浅色主题下是纯白不透明），盖住了所有放在 GPUI 视图后面的原生玻璃。所以之前无论用 GPUI `Blurred`、`NSVisualEffectView` 还是 `NSGlassEffectView`，透明区域都只看到白色。

**现在的实现**：

- `glass.rs::install_sidebar_glass`：
  - 通过 `HasWindowHandle` 拿到窗口和 GPUI 的 NSView
  - `window.set_background_appearance(Transparent)`
  - 创建 `NSVisualEffectView`（`material = Sidebar`、`blendingMode = BehindWindow`、`state = Active`），把它设为 `window.contentView`
  - 把原 contentView（含 GPUIView）加回 effect view 上方，并清空原 contentView / GPUIView 的 layer 背景、设 `isOpaque = false`（同纯 AppKit 测试成功的结构）
  - 切浅/深时同步 `NSAppearance` 到 effect view
- `app.rs::sync_native_appearance`：玻璃安装成功后，把 `gpui_component::Theme` 的 `tokens.background` / `colors.background` 的 alpha 清为 0，RootPlugin 不再画白色底
- `shell_background`：`glass_active()` 时返回透明，topbar / 一级功能栏透出 Sidebar 玻璃
- 二级栏（项目栏 / 首页二级栏）：dark `#1d1d1d` / light `#fdfdfd`（用户色卡）；内容区：dark `#181818` / light `#ffffff`（14px 圆角容器 + 5px 玻璃边）——分别从 `Palette.secondary_bg` / `Palette.content_bg` 读取
- **配色统一管理**：语义色统一在 `theme.rs::Palette`（light/dark 两套）；`content_bg` / `secondary_bg` / `shell_bg` / `glass_shell_tint` / `rail_idle_icon` 都在 Palette 里，`app.rs` 已无字面量颜色。仍留在 `theme.rs` 之外的：`discovery_editor.rs` 的弹窗专用色（well/wash/overlay/白色开关圆点）与原生玻璃层的 NSAppearance/material（非配色 token）
- **浅色玻璃提亮**：`glass_shell_tint` light = `rgba(255,255,255,0.55)`（dark = 透明），叠在 Sidebar 玻璃上；浅色 topbar / 一级功能栏实测从 `(226,226,226)` / `(212,213,213)` 提到 `(242,242,242)`，更接近旧端浅色玻璃；二级栏 `#fdfdfd` / 内容 `#ffffff` 不变
- `NSGlassEffectView` 实验路径保留在 `glass.rs` 但未启用（allow dead_code）
- Windows / Linux 仍是实色分层；预览启动开关：`FISHBONE_START_DARK=1 FISHBONE_START_COCKPIT=1`

![首页 · macOS Sidebar 玻璃已生效](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-glass.png)

> 纯 AppKit 对照测试：`docs/screenshots/glass-appkit-comparison.png`（左 NSGlassEffectView 空 / 中 NSGlassEffectView+content / 右 NSVisualEffectView sidebar）

## 旧版菜单图标（1:1 SVG）

一级功能栏与首页二级菜单的 icon 已换回老端原版 SVG，不再用 gpui-kit 的近似图标：

- 来源：`desktop-client/src/renderer` 的 `ProjectHomeGlyphs.tsx` / `ProjectGlyphs.tsx` / `CollectionsGlyph.tsx` / `DiscoveryMark.tsx` / `common/ui.tsx` 与 `public/branding/{fishbone-small,settings,settings-active,inspiration,inspiration-active}.svg`
- 全部内嵌在 `crates/fishbone-app/src/old_icons.rs`（约 38KB），用 GPUI `svg().data(...)` + `text_color` 让 `currentColor` 跟随状态色
- 一级功能栏：旧 `.fn-btn` 几何（40/37.5px 方按钮、radius 12、gap 6、active 背景 `rail-active`）
  - 首页 = ProjectHomeMark（active 实心 / idle 线框）；项目 = ProjectGlyphActive/Idle（17.5px）；灵感 = inspiration.svg/active（13.17×18）；收藏 = CollectionsGlyph（实心双星 / 镂空星，18）；发现 = DiscoveryMark（21，实心 / 线框指南针）；设置 = settings.svg/active（18.64×18）；Logo = 旧 fishbone-small.svg（30px，白底圆角）
  - idle 颜色按旧 CSS：home / projects / inspirations / settings `#808080`，collections / discovery `rail_icon`；active `rail_icon_active`
- 首页二级菜单：待办 = 旧 `check`、调用 = 旧 `mcp-hex`、代码 = 旧 `code`（16px，active `ink2` / idle `muted`）

![首页 · Sidebar 玻璃 + 旧版菜单图标](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-glass.png)

浅色模式同套 token：二级栏 `#fdfdfd`（图1）/ 内容区 `#ffffff`（图2）；玻璃外壳用 `glass_shell_tint` 提亮：

![浅色模式 · 玻璃外壳提亮](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-light-glass.png)

## UI 稿对齐（进行中）

### 顶栏分割线对齐（首页 / 项目）

顶栏「折叠按钮 | 标题」之间的竖线不再用固定 spacer，而是按下面二级栏宽度动态计算：

- 目标 x = `FUNCTION_RAIL_WIDTH (60) + 二级栏宽度`（首页 120 → 180；项目 252 → 312）
- 顶栏行从 TitleBar 内建左 padding 后开始，额外 spacer = 目标 − (titlebar_pad + 60 + 28)，再放 `v_separator`
- 实测（driver）：首页顶栏分割线 x=360px、二级栏/内容分割线 x=360px；项目页两者都是 x=624px（2x 截图）
- 项目侧栏折叠时没有二级栏，顶栏分割线回到默认位置（不硬撑 252 宽）

### 首页 · 新 UI 稿对齐（进行中）

对照新首页 UI 稿：

- 左侧一二级菜单：一级 60px 功能栏；**仅首页** 120px 二级栏（待办 / 调用 / 代码，32px 高 / 圆角 8 / 13px 字号，对齐老端 `CockpitRail`）；顶栏标题「首页」
- 容器：**二级菜单与右侧内容共用一张 14px 圆角 `.work-area` 容器**（`overflow: hidden` 统一裁切），内容区左侧 1px 分隔线，右/下留 5px 玻璃边（对齐老端 `.work-area { margin: 0 5px 5px 0 }`）；项目工作台也走同一个容器
- 二级栏自己的底色是深色，GPUI 的 `overflow_hidden` 只按矩形裁切，会盖住容器圆角，所以二级栏额外显式 `rounded_tl(14) + rounded_bl(14)`（项目栏同）——左上、左下都是 14px 圆角
- 头部问候：`12月22日星期二` + `今天，先处理这 8 件` + `5 个 Bug 卡着发布 · 66 条等你验收 · TaokoPlay 已经 20 天没动`（动态计算）+ 右上「刷新」
- 项目筛选：`＋ 筛选项目` 按钮**固定在筛选行第一个位置**（chips 前面），其后是活跃项目（有未完成任务）前 10 个胶囊，可点击隐藏/恢复并按项目过滤全部数据；点击按钮打开**下拉菜单**（Popover，宽 230 / max-h 320）：每个 cell 高 28 / 圆角 6、行间 gap 4；20px 圆角项目小图标在选中/悬浮高亮框内上下各留 4px，**右侧 ✓**（当前显示，用 muted 弱化）；✓ = 当前显示，点击可连续勾选/隐藏且菜单保持打开；有隐藏项目时顶部出现「全部项目」重置（带图标/文字对齐占位）；菜单关闭后按钮恢复虚线描边
- KPI 4 卡：待我处理（收集箱/待评估/已排期）· 进行中（修复中/开发中）· 待验证（N 条超过 3 天）· 阻断发布（有 Bug 未关，暂不建议发版）；`cockpit_header` 浅灰底（今日待办卡片表头色：light `#f7f7f7` / dark `#28282a`，不是页面白底）、无边框、r10、p 12/14、标签 11.5/600、数值 22/600 line-height 1.2、副文案 11；图标 16，只有「阻断发布」的数值是红色
- 今日待办：旧端 `.cockpit-todo` 规格：行 p 9/16、gap 11、1px 底部 line、最后一行无底线；徽章 36×22 r6（tone 12% 底）、标题 13、meta 11.5 带灰点、flag 10.5/r4、右侧 11.5；排序说明「按「阻断 → 优先级 → 等待时长」排序」
- 风险雷达：旧端 `.cockpit-risk` 规格：行 p 12/16、gap 11、32×32 r8 图标块（tone 13% 底，17px Tabler 旧 icon）、标题 13、副文案 11.5；4 项（阻断版本 / 超 7 天没动 / 需求没挂版本 / 待验证堆积）
- 项目进度：旧端 `.cockpit-health` 五列表格（项目 / 需求统计 / BUG 统计 / 版本 / 最近改动）；行 min-h 54、p 9/16、gap 12，表头 min-h 34 / 11.5 muted；统计列为 `done / total` + 3px 进度条 + 今日 +N；版本显示 `vX + 状态`，最近改动显示 N 天前（≥7 天 amber）；按「最久没改动」排序，空项目不进表；点击行进项目
- 右上刷新：旧端 `.set-btn`：h28、px13、gap6、r8、`fill` 底无边框、13/600 `ink-2`、14px 图标、顶部 mt6
- 卡片表头统一：14/600 标题 + 11.5 muted 提示，p 13/16、`cockpit_header` 底 + 1px 底线；卡片主体为 `surface` 底 / 1px line / r14；内容区 p 24/40/32、section gap 18，1.65fr:1fr 双列（risk 宽 438，gap 18）
- `调用` 概况页已对齐（见下节）；`代码` 目前仍为占位页

![首页 · 新 UI 稿对齐](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-aligned.png)

> 之前只对齐二级菜单时的截图：[ui2-home-two-level-menu.png](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-two-level-menu.png)

### 首页「筛选项目」下拉菜单

- `＋ 筛选项目` 按钮**固定在筛选行第一位**（chips 前），与 chips 同一行 `flex_wrap`；chips 始终只展示活跃项目前 10 个，隐藏后的 chip 保持 45% opacity；去掉旧的 `cockpit_show_all_projects` 状态
- 按钮用 `ButtonCustomVariant`：**hover 与 active/selected（菜单展开）共用 `control_hover_bg`**（light `#f5f5f5` = 实测 hover 色 / dark `#343437`），所以菜单展开后的底色和鼠标移上去时完全一致（不再是深一档的 `#d4d4d4`）；hover 前景 `ink`，虚线描边保留
- 点击按钮在下方弹出 230×max320 下拉菜单（gpui-component `Popover` + `Button` 触发）
- 菜单 cell：**高 28**、px8、gap8、圆角 6，**行间 gap 4**（菜单容器 p6 / max-h 420）；20px 圆角项目小图标垂直居中，在选中/悬浮高亮框内部上下各留 4px；内容为左图标 + 12.5px 项目名（flex1 占满）+ **右侧 ✓**；`✓` 表示当前显示，未勾选表示已隐藏；点击行切换 `cockpit_hidden_projects`，菜单保持打开可连续多选
- **注意 flex_none**：菜单是 `max-h` 的滚动列，GPUI flex 子项默认会被压缩；早先写 h52/h44 实际被压回 ~24px 高，所以高亮框一直没变高。现在每个 cell 加 `.flex_none()`，h28 生效（实测 2x 行距 64px = 28 + 4 gap）
- 有隐藏项目时，列表顶部出现「全部项目」行（20px 图标占位 + 文字 + 右侧 14px 勾选占位，保证文字/右勾与项目行对齐），点击清空隐藏集合并重置；没有隐藏项目时不显示
- 实测 driver：打开菜单 → 关闭「漂亮书」→ 待办切换为含 FishBone 的过滤结果且菜单仍开 → 点「全部项目」恢复全部 ✓；截图 [ui2-home-project-filter.png](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-project-filter.png)

### 首页布局对齐旧端 · 2026-12-23 微调

按老端 `.cockpit-*` / `.set-btn` CSS 逐项对齐：

1. **KPI 卡**：`fill` 底、r10、p 12/14；标签 11.5/600 + 16px 图标 gap7；数值 22/600 line-height 1.2，margin 6/4；副文案 11；只有「阻断发布」数值红色；新增 Palette `cockpit_blue/amber/green/red`（light `#2759ad / #88580e / #217551 / #c93a3a`，dark `#91b7ff / #f0c479 / #81cfaa / #ff6b6b`）
2. **今日待办 / 风险雷达**：卡片表头旧样式（`cockpit_header` 底 + 底线，p 13/16，标题 14/600，提示 11.5）；待办行 p 9/16、gap 11、1px 分隔线，徽章 36×22/r6 tone 12%，meta 11.5 + 6px 灰点，flag 10.5/r4，右侧 11.5；风险行 p 12/16、gap 11、32×32/r8 图标块（tone 13%，旧 Tabler icon），标题 13，副文案 11.5；不再有外层 padding / 行间圆角
3. **项目进度表**（补齐）：五列 项目 / 需求统计 / BUG 统计 / 版本 / 最近改动；表头 min-h 34，行 min-h 54 p 9/16 gap 12；`done / total` 14/12 + 3px 进度条 + 今日 +N；版本 `vX + 状态`，最近改动 N 天前（≥7 天 amber）；按最久没改动排序、无任务/版本项目不进表；点击行进入项目。**列对齐**：表头与每行共用同一套列宽（项目 flex1、需求 220、BUG 220、版本 198、最近改动 143，gap 12），统计列再包 220px 容器，内部 `.stat` 按旧端 `max-width:152px` 左对齐，因此表头文字与数值列起点严格一致。截图：[ui2-home-progress.png](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-progress.png)
4. **刷新按钮**：h28、px13、gap6、r8、`fill` 底无边框、13/600 `ink2`、14px 图标、mt6；hover `fill_hover` + `ink`
5. **公共组件抽离**（`widgets.rs`）：首页「今日待办 / 风险雷达 / 项目进度」三张卡统一使用 `widgets::TableCard::cockpit(header, palette)`（14px 圆角、自动高度表头、13×16 内边距、`cockpit_header` 底色、公共行分隔线）；`cockpit_card_head(title, hint, p)` 只返回标题/提示内容行，`cockpit_flag(label, color, bg)`（旧 `.flag`）、`cockpit_progress_stat(completed, total, today, color, p)`（旧 `.stat`）仍是单元格辅助。旧 `cockpit_card` 外壳已移除

### 图表 1:1 对齐旧端 HomeTrendChart（2026-12-23）

调用记录的两张分布图和项目概况的「新增趋势 / 完成趋势」共用 [TrendChart](crates/fishbone-app/src/widgets/trend_chart.rs)。页面负责业务统计与时间分桶，组件负责卡片、工具区、图例、空态、[绘图和悬浮读数](crates/fishbone-app/src/widgets/trend_chart/plot.rs)。

接入示例（`p` 是当前页面的 `Palette`）：

```rust
use crate::widgets::{ChartData, TrendChart};

let mut data = ChartData::new([("需求", p.type_req), ("BUG", p.type_bug)]);
data.push("12/17", "周四", [19., 7.]);
data.push("12/18", "周五", [11., 0.]);
let chart = TrendChart::new("daily-counts", "每日统计", data, p)
    .compact()
    .empty_title("暂无统计数据");
```

将 `chart` 直接传给 `.child()`。同屏每张图使用独立、稳定的 ID。默认是项目概况的标准面板，`.compact()` 切换为调用记录的紧凑布局，`.tools(...)` 接收标题右侧控件，`.empty_hint(...)` 设置空态说明。数据按时间顺序追加，数值顺序对应序列定义，缺失项补零，多余项不参与绘制和统计。

- **曲线**：单调三次插值（Fritsch–Carlson，移植旧端 `monotonePath`，不过冲）；`stroke-width: 2.2`、圆头 `line_cap` / 圆角 `line_join`
- **数据点**：空心点（`surface` 底 + 同色 2px 描边），半径 3.2（点数 >18 时为 2.4）；**0 值不画点**
- **面积**：贴曲线渐变，顶部 alpha `0.34` → 底部 `0.01`（dark `0.16` → `0`）
- **网格**：横线 `line` 1px 全刻度；竖线只在有日期标签的位置（首尾除外）且 opacity 0.6；无坐标轴线/刻度短线
- **轴**：`yScale` 旧算法（步长 1 / 2 / 2.5 / 5 / 10，≤4 段），刻度 11px muted；x 标签按 46px 间距节流，始终保留最后一天
- **边距**：left 38 / right 16 / top 10 / bottom 24（与旧端 `MARGIN` 一致）
- **图例**：底部居中，11.5px `ink2` 标签 + muted total；色条 14×2.5、圆角 2；gap 14/4、padding-top 4、min-height 22；点击图例可隐藏 / 恢复曲线，至少保留一条可见曲线。曲线、面积、点和 Y 轴用可中断的 180ms ease-out 过渡，快速反向点击从当前状态继续，隐藏后 Y 轴按剩余曲线重算
- **项目概况面板**：h272、p 12/16、gap14、r12、标题 12.5/600；浅色底 #f7f7f7（`cockpit_header`）/ dark surface；标题行右侧时间窗 tabs
- **完成趋势空态**：复用旧端 `empty-state.png`（已拷到 `crates/fishbone-app/assets/empty-state.png`），显示「最近 N 天暂无完成」+「需求标记已完成、BUG 标记已验证后，这里会画出趋势」+ 需求/BUG 0 图例；新增趋势空态同理
- **调用图表**：旧端 `.calls-stat-chart` 尺寸：标题 11.5/600 `ink2`，图表总高 170（绘图 + 图例），卡片 `fill` 底 r10 p12/14；“今天”按小时补 24 点、x 标签按旧规则节流
- **悬浮读数**：鼠标进入绘图区后按横向位置吸附到最近的日期或小时，显示竖虚线、放大的实心点和各序列数值。浮窗在右半区自动换到左侧，移出后消失。90 天视图标注「当周合计」。[悬浮效果](docs/screenshots/ui2-calls-hover.png)
- 实测截图：[项目概况 · 新增/完成趋势](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-home-charts.png) · [调用记录 · 概况](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-calls-overview.png)

### 首页 → 调用记录（概况页，2026-12-23 起）

老端 `CallRecordsSettings` 的概况页已搬到 `crates/fishbone-app/src/calls_page.rs`（数据读取在 `crates/fishbone-core/src/activity.rs`），`app.rs` 只保留 `CockpitTab::Calls => self.render_calls(cx)` 分发。

- **数据源**：与旧端同目录的 `activity.sqlite` 预聚合表 `activity_daily_stats` / `activity_hourly_stats`（只读）；路径优先级 `FISHBONE_ACTIVITY_DB` → `FISHBONE_DB` 同目录 `activity.sqlite` → `~/Library/Application Support/FishBone/activity.sqlite`。预览：`/tmp/fb-live-preview.sqlite` + `/tmp/activity.sqlite`
- **标题区**：`调用记录` 34px + 旧端说明文案；`概况 / 明细` 分段 tabs（任务 tabs 同款：外底 fill、active surface）
- **时间范围**：今天 / 近 7 天 / 全部（`set-tabs`：h26/p3/r10）；今天读小时表（24h 补零曲线），其余读天表；切换后重查 stats
- **凭证筛选**：`全部凭证` 下拉（Popover，选中后关闭）；选项来自 `activity_daily_stats` 出现过的 client（按最近使用排序）
- **刷新 / 清理**：刷新重查；清理弹自定义遮罩确认弹窗（`operations` 明细删除，预聚合统计保留）
- **4 指标卡**：调用次数（成功/失败/部分成功）、成功率（<90% 红色）、平均耗时（ms / s）、活跃凭证（distinct client）；`cockpit_header` 底（浅色 `#f7f7f7` / 深色 `#28282a`）、r10、p 12/14、22/600 数值
- **两张分布图**：按领域 / 按动作，取总量前 3 各画一条面积线（蓝 `type_req` / 红 `type_bug` / 青 `type_ins`）；复用上节的 `TrendChart` 紧凑布局，面板同样使用 `cockpit_header` 底色（浅色 `#f7f7f7`），底部图例显示合计，Y 轴按旧端 `yScale` 取整刻度。
- **项目统计表**（套用项目进度表视觉）：`项目 | 领域 top4 | ‖ | 动作 top4 | ‖ | 调用 成功 失败 成功率 平均耗时`；字号继承公共 `TableCard` 默认 13px（表头与行一致），表头统一使用 `Palette.table_head`（浅色 `#f7f7f7`）+ 排序箭头，默认按调用量降序，所有列可点排序；0 值淡出为 `—`、失败有值/成功率<90% 红色；行 hover + 点击进入项目；无关联项目显示 `无 / 无关联项目`
- **明细 tab**：后台只读查询 `operations`，按时间范围 / 项目 / 动作 / 凭证筛选；行展示时间、状态胶囊、凭证、动作、文档路径、项目头像与名称，带 `↗` 的成功记录可点击打开右侧详情抽屉；抽屉按旧端 `CallRecordDetailDrawer` 显示项目/凭证/时间副标题，按对象类型加载真实项目、任务/BUG、灵感、版本或知识库文档，正文以 Markdown 渲染，支持顶栏类型标签、头部/底部关闭和点击外部关闭；抽屉右缘贴齐内容区，打开/关闭按旧端 260ms `cubic-bezier(.22,.61,.36,1)` 滑入/滑出；支持每页 100 条加载更多；统计表清理仍只删除明细、不影响预聚合数据
- **核心单测**：`activity.rs` 新增调用流水分页/筛选测试；app 覆盖图例相关图表状态和调用缓存，core/app 全量回归通过
- **公共表格组件**：`widgets::TableCard`（`widgets/table_card.rs`）统一默认字号 13px、圆角裁切、边框、表头底色与行分隔线，提供两种样式：调用记录表用 `TableCard::new`（12px 圆角、42px 固定表头、`Palette.table_head` 浅色 `#f7f7f7` / 深色 `#28282a`），首页三张 cockpit 卡用 `TableCard::cockpit`（14px 圆角、自动高度表头、`Palette.cockpit_header`）。概况项目统计表、明细表与待办三张卡都基于该底座；概况项目表的表头与行不再单独写字号，直接继承公共默认。明细行封装为 `widgets::CallRecordTable` + `CallRecordRow`，负责状态胶囊、两行动作和可选 footer；页面提供显示层数据、加载/空/错误状态和 `on_open` 回调

![首页 → 调用记录 · 概况](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/ui2-calls-overview.png)

### 第 1 页 · 编辑规则 / GitHub（规则配置 → 规则信息）

入口：**设置 → 发现规则 → GitHub 卡片「编辑规则」**（`open-discovery-rule-editor` → `discovery-editor` overlay）。

- 1160×800 模态框（`discovery_editor.rs`）：标题栏「编辑规则 / GitHub」+ 关闭 X；顶部 `基础信息 / 规则配置` tabs + 右侧 `</> JSON`；底部「待验证」+ 取消 / 运行测试 / 保存修改（未通过测试时置灰）
- 暗色色值取旧端 token：模态底 `#232325`、侧栏 well `#29282b`、激活 tab `#343437`、边线 `#333336`、主文字 `#f2f2f2`、muted `#8a8a8d`、开关绿 `#30d158`
- 左侧 268px 工作台：列表（基础请求 / 搜索请求 · GET）、发现 2（热门仓库 / 最近更新 / 分类筛选 6 +）、详情 4（概览 / README / 版本发布 / Issues）；选中态、开关均可点击
- 中间 `规则信息 / 对象验证 / 测试结果` tabs：第 1 页为字段映射表（8 行 GitHub 字段：标识 ID / 标题 / 作者 / 关键指标 / 语言 / 简介 / 链接 / forks），列为 显示名 / 取值路径 / 类型 / 必填 / 默认值 / 删除；右侧「解析结果」8 行预览（1296269、octocat/Hello-World、4093、未命中、…、8141）
- 交互：规则/基础信息 tab、侧栏选中、5 个发现/详情开关、运行测试（状态改为「测试通过」）、取消 / 关闭
- 本轮为**样式对齐页**：字段为只读展示；「基础信息」页为静态表单预览；对象验证 / 测试结果页为占位；JSON 按钮、保存写库与真实编辑逻辑待后续页/轮次

| UI 稿第 1 页 · 规则信息 | 基础信息 tab |
|---|---|
| ![编辑规则 GitHub](docs/screenshots/ui1-rule-editor.png) | ![编辑规则基础信息](docs/screenshots/ui1-rule-editor-base.png) |

## 截图

| 项目概况 · 数据 | 任务清单（搜索过滤） |
|---|---|
| ![项目概况](docs/screenshots/overview.png) | ![任务搜索](docs/screenshots/task-search.png) |

| 任务状态 + 分类筛选（已完成 功能 = 15） |
|---|
| ![任务筛选](docs/screenshots/task-filters.png) |

| 新建任务 | 任务详情（编辑 / 状态 / 删除） |
|---|---|
| ![新建任务](docs/screenshots/new-task-dialog.png) | ![任务详情](docs/screenshots/task-detail.png) |

| 新建项目 | 编辑项目 |
|---|---|
| ![新建项目](docs/screenshots/new-project-dialog.png) | ![编辑项目](docs/screenshots/edit-project-dialog.png) |

| 版本迭代 | 知识库（文档列表 + Markdown 预览） |
|---|---|
| ![版本迭代](docs/screenshots/versions.png) | ![知识库](docs/screenshots/knowledge.png) |

| 新建版本 | 编辑版本（预填） |
|---|---|
| ![新建版本](docs/screenshots/new-version-dialog.png) | ![编辑版本](docs/screenshots/edit-version-dialog.png) |

| 知识库编辑原文 | 保存后回到 Markdown 预览 |
|---|---|
| ![知识库编辑](docs/screenshots/knowledge-edit.png) | ![保存后的预览](docs/screenshots/knowledge.png) |

| 版本发布记录（正式 build 内嵌在版本下） | 已发布 tab 筛选 |
|---|---|
| ![版本发布记录](docs/screenshots/versions.png) | ![版本筛选](docs/screenshots/version-filter.png) |

| 新建发布记录 | 新建后出现在版本下（内测 2） |
|---|---|
| ![新建发布记录](docs/screenshots/new-build-dialog.png) | ![新建后](docs/screenshots/version-build-created.png) |

| 任务版本筛选（v0.8.0 = 5 条） | 标签搜索（收藏 = 17 条） |
|---|---|
| ![版本筛选](docs/screenshots/task-version-filter.png) | ![标签搜索](docs/screenshots/task-tag-search.png) |

![版本删除确认后回到 42 个版本](docs/screenshots/version-delete.png)

| 全局搜索（收藏 = 26 条结果） | 点任务结果跳转 → 任务详情 |
|---|---|
| ![全局搜索](docs/screenshots/global-search.png) | ![全局搜索跳转](docs/screenshots/global-search-jump.png) |

| 全部项目范围（收藏 = 36 条，任务 26） | 跨项目点结果 → 自动切项目 + 打开详情 |
|---|---|
| ![全部项目搜索](docs/screenshots/global-search-all.png) | ![跨项目跳转](docs/screenshots/global-search-all-jump.png) |

| 项目记忆预览 | 项目记忆编辑 |
|---|---|
| ![项目记忆](docs/screenshots/project-memory.png) | ![项目记忆编辑](docs/screenshots/project-memory-edit.png) |

| 设置 · 通用 | 设置 · 外观 |
|---|---|
| ![设置通用](docs/screenshots/settings-general.png) | ![设置外观](docs/screenshots/settings-appearance.png) |

| 设置 · 存储 | 设置 · 关于 |
|---|---|
| ![设置存储](docs/screenshots/settings-storage.png) | ![设置关于](docs/screenshots/settings-about.png) |

| 关联灵感筛选（1 / 60） | 设置 · 项目分类 |
|---|---|
| ![关联灵感筛选](docs/screenshots/task-related-filter.png) | ![项目分类](docs/screenshots/settings-categories.png) |

| 甘特图 · 月 | 甘特图 · 年 |
|---|---|
| ![甘特图月](docs/screenshots/gantt.png) | ![甘特图年](docs/screenshots/gantt-year.png) |

![代码 Git 统计](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/code-tab.png)

| 知识库文件树 | 双链可点击（欢迎 → 打开 00 索引/欢迎.md） |
|---|---|
| ![知识库文件树](docs/screenshots/knowledge-tree.png) | ![双链跳转](docs/screenshots/knowledge-wikilink-open.png) |

| 全局灵感池（12 条） | 已采纳筛选（1 条） |
|---|---|
| ![全局灵感池](docs/screenshots/global-inspirations.png) | ![已采纳](docs/screenshots/global-inspirations-adopted.png) |

| 新建灵感 | 采纳 / 放弃 / 恢复操作（状态 tab 实时更新） |
|---|---|
| ![新建灵感](docs/screenshots/new-inspiration-dialog.png) | ![采纳后](docs/screenshots/global-inspirations-adopted.png) |

| 编辑灵感（预填） | 保存后卡片更新 |
|---|---|
| ![编辑灵感](docs/screenshots/edit-inspiration-dialog.png) | ![保存后](docs/screenshots/after-edit-inspiration.png) |

![控制舱跨项目总览](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/cockpit.png)

![发现页（GitHub 趋势缓存）](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/discovery.png)

| 收藏 · 素材缩略图网格（24/页） | 收藏 · 视频筛选（2 条） |
|---|---|
| ![收藏](docs/screenshots/collections.png) | ![收藏视频](docs/screenshots/collections-video.png) |

| 知识库反向链接（被 1 篇引用） | 设置 · MCP 与技能（只读） |
|---|---|
| ![反向链接](docs/screenshots/knowledge-backlinks.png) | ![设置MCP](docs/screenshots/settings-mcp.png) |

![设置 · 更新](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/settings-updates.png)

![真实项目图标（项目栏 / 概况 Hero）](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/project-icons.png)

| 删除项目确认框 | 删除后自动切到下一个项目 |
|---|---|
| ![删除项目确认](docs/screenshots/delete-project-confirm.png) | ![删除后](docs/screenshots/after-project-delete.png) |

| 设置 · 知识库权限（只读） | 设置 · 发现规则 |
|---|---|
| ![知识库权限](docs/screenshots/settings-vault-permissions.png) | ![发现规则](docs/screenshots/settings-discovery-rules.png) |

| 编辑项目 · 图标路径 | 保存后图标立即更新（带 hash 的临时文件） |
|---|---|
| ![编辑项目图标](docs/screenshots/edit-project-icon.png) | ![图标更新后](docs/screenshots/after-project-icon.png) |

| 知识库大纲（项目总览 3 个标题） | 点「开发约定」滚动到文末 |
|---|---|
| ![知识库大纲](docs/screenshots/knowledge-outline.png) | ![大纲滚动](docs/screenshots/knowledge-outline-scrolled.png) |

![任务详情 · 来源与附件](/Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust/docs/screenshots/task-attachments.png)

![深色主题](docs/screenshots/dark.png)

> 截图来自 `GPUI_KIT_DRIVER=stdin cargo run -p fishbone-app --features driver` 的真实窗口捕获；
> 数据是旧端 SQLite 的同一份 FishBone 项目（写入验证用 `/tmp` 副本）。

## 架构（目标形态）

```
crates/
  fishbone-core/    纯领域层：SQLite、统计、Vault 扫描、版本号比较
  fishbone-app/     GPUI Kit 界面（main.rs / app.rs / theme.rs / widgets.rs）
```

- **core 不依赖 GPUI**：如果将来 UI 方案变化，核心不需要改。
- 读取旧端 schema 的 `db_projects`、`db_requirements`、`db_bugs`、`db_versions`、
  `db_inspirations`、`db_materials`、`db_material_folders`、`db_project_repos`。
- 时间趋势与旧端 `src/renderer/trendSeries.ts` 同算法：7/14/30 天按日，90 天按周；
  新增看创建时间，完成看 `updateTime`（且仅 done / verified 状态）。
- 版本号排序与旧端 `compareVersionNumbers` 一致（逐段数值比较）。

## 当前已迁移（W0 – W39）

- 三栏骨架：顶栏（TitleBar + 侧栏折叠 + 主题切换）、功能栏、项目栏（可折叠子导航）、内容区
- 项目概况 · 数据：KPI 卡片（需求/BUG/版本/灵感/知识库）、7 天迷你柱、新增/完成趋势图
  （7/14/30/90 天切换）
- 项目概况 · 灵感 / 详情（含项目元信息）
- 任务清单：需求 / BUG 两个子表；行首 40px 等级徽章、单行描述、分类 / 版本 / #标签 chips、
  三档状态胶囊、标题 + 状态 + 创建时间 + 更新时间四列
- **任务写入（W1/W2）**：新建需求 / BUG 对话框（标题、描述、优先级/严重度、分类、标签）；
  点任务行打开详情对话框，可改标题/描述/等级/分类/标签、快速切换状态、删除（带确认）
- **任务搜索与排序（W3）**：搜索标题 / 描述（实时，显示「匹配 N / 共 M 条」）；
  排序（最新创建 / 最近更新 / 标题 A→Z）、清空筛选
- **设置页（W14–W27）**：左侧 9 项分组导航（个人 / 项目 / 集成 / 其他）；通用 / 外观 / 存储 / 关于 / 项目分类 可交互；
  MCP 与技能 / 知识库权限 只读；更新为说明 + GitHub Releases 链接；发现规则展示缓存说明
- **项目记忆（W13）**：概况「项目记忆」页签：TextView Markdown 预览 → 「编辑」Textarea →
  「保存」写 `db_projects.memory` + `updateTime` → 刷新项目并回预览；空态有引导；取消放弃
- **全局搜索跨项目（W37）**：搜索范围切换「当前项目 / 全部项目」；全部项目覆盖 需求 / BUG（`cockpit_*`）、
  版本（`all_versions`）、灵感（`global_inspirations`），结果带项目名；点击结果自动切到所属项目并打开详情/编辑器；
  知识库文档仍限当前项目；`global-search-scope-current/all` test ids
- **灵感内容编辑（W36）**：`update_inspiration(id, project, content, source, tags)`；灵感卡片新增「编辑」按钮，
  复用新建对话框预填（所属项目 / 内容 / 来源 / 标签），保存后刷新全局池与项目灵感；`stop_propagation` 不跳项目
- **MCP HTTP 传输（W35）**：`fishbone --mcp-http [port]`（默认 47821）提供 `POST /mcp` streamable HTTP；
  Bearer 鉴权复用旧端 `mcp.json` 的 keys（或 `FISHBONE_MCP_TOKEN`）；无/错 token → 401；通知 → 202；
  请求/响应为 JSON-RPC 2.0 JSON；与 stdio 共用 11 tools；GUI 内服务开关 / 凭证管理仍未迁移
- **灵感操作（W34）**：core 新增 `create_inspiration` / `update_inspiration_status`；
  灵感页右上「新建灵感」对话框（所属项目 Select / 内容 Textarea / 来源 / 标签）→ 新卡片置顶；
  卡片右上提供 采纳 / 放弃 / 恢复 按钮（`inspiration-adopt/drop/restore-<id>`），`cx.stop_propagation()` 不触发卡片跳转；
  操作后刷新 tab 计数、项目灵感与全局池
- **MCP stdio 写入工具（W33）**：在 W32 的 7 个只读工具之外新增 4 个写入工具：
  `create_requirement`（P0–P3）、`create_bug`（blocker/critical/major/minor）、`update_task_status`（枚举校验）、
  `create_version`（三段版本号 / 状态枚举）；共 11 tools；CLI 在 `/tmp` 副本验证写入成功
- **MCP stdio 只读服务（W32）**：`fishbone --mcp-stdio` 走 newline-delimited JSON-RPC 2.0；
  支持 initialize / ping / tools/list / tools/call（7 个只读工具：list_projects、get_project_context、
  list_requirements、list_bugs、list_versions、list_documents、read_document）；通知不回复；
  HTTP 47821 + Bearer 凭证、写工具与技能管理仍未迁移
- **任务来源 / 附件（W31）**：`TaskAttachment` + `task_attachments(kind, id)` 解析旧库 `attachments` JSON；
  任务详情对话框新增「来源」与「附件（N）」：图片显示 64px 缩略图（`app_support_dir/attachments/<path>`），
  非图片 / 缺失文件显示图标占位；显示文件名与大小；当前只读（不能新增 / 删除附件）
- **知识库标题导航（W29）**：预览改用持久 `TextViewState`（`Entity<TextViewState>` 随文档重建，保留滚动/选择/链接点击）；
  从渲染后 Markdown 提取 `#`–`######` 标题（跳过 fenced code）生成「大纲」chip 行；
  点击 → `rendered_text().range_for_source(heading_range)` → `state.reveal_range(...)` 滚动到标题；
  实测《架构说明》点「开发约定」滚到底部
- **项目图标编辑（W28）**：编辑项目对话框新增「项目图标（本地图片路径，可选）」Input → 读本地 png/jpg/webp/svg →
  base64 data URL → `update_project_icon` → 重算临时图标路径（文件名带内容 hash，避开 GPUI 按 path 的图片缓存）→ 项目栏 / 概况 Hero 立即更新
- **设置 · 知识库权限（W27）**：新增 `VaultPermission` / `all_vault_permissions`；只读展示当前项目知识库规模、
  当前/全库显式限制数量与列表（denyRead / denyWrite pill）；空态说明 MCP 可读写全部知识库内容；注明两把锁编辑/继承未迁移
- **设置 · 发现规则（W27）**：展示发现缓存条数（12）、当前来源 GitHub 趋势、在线抓取未接、规则编辑未迁移
- **删除项目（W26）**：编辑项目对话框左下「删除项目」→ 红色确认框（旧端同款警示文案）→ `delete_project`：
  需求 / BUG / 版本 / 发布记录 / copy / vault 权限全部删除；灵感是全局资产，`projectId` 置空保留；
  删除当前项目后自动选中列表第一个项目；DB 用事务；core 新增 `deletes_a_project_and_its_tasks_versions` 回归
- **真实项目图标（W25）**：读取 `db_projects.icon` 的 data URL（png/webp/jpg/svg），base64 解码到系统临时目录
  `fishbone-rust-project-icons/<id>.<ext>`，`project_avatar` 优先 `img(...).object_fit(Cover)`，无图标回退首字母；
  项目栏、控制舱卡片、概况 Hero 三处同时生效
- **知识库反向链接（W24）**：打开文档时扫描其它文档的 `[[…]]`（跳过代码块），在预览顶栏下方显示「被 N 篇引用」chip，
  点击可打开来源文档；编辑保存后重算；当前 `00 索引/欢迎.md` 显示被 `项目总览` 引用
- **设置 · MCP 与技能（W24）**：只读解析旧端 `Application Support/FishBone/mcp.json`：开关 / 允许写入 / HTTP / 端口 47821 /
  端点 / 4 个凭证（name、profile、可写、最近使用），token 不显示；注明 Rust 端 MCP server 尚未迁移
- **设置 · 更新（W24）**：当前 fishbone-rust 0.1.0、旧端对照 v0.26.0、更新通道未接入；「打开 GitHub Releases」按钮
- **收藏页（W23）**：`MaterialItem` 扩展 size/tags/source/folder/rating/status + `all_materials`（JOIN 文件夹名）；
  功能栏「收藏」：全部 167 / 图片 165 / 视频 2；24 个/页、上一页/下一页、总页数；
  卡片显示 `img(local path)` 缩略图（cover 裁切）、文件名、相对路径、文件夹、大小、★评分；视频用占位图；
  素材根目录读取 settings.json 的 `materialCollectionPath` → `defaultProjectDir/Asset/Collect` → `~/Documents/FishBoneLib/Asset/Collect`
- **发现页（W22）**：`DiscoveryItem` / `discovery_items` 解析 `db_discovery` 的 cache JSON（取 items 最多的条目，当前 12 条 GitHub 趋势）；
  功能栏「发现」页显示序号、owner/repo、语言、GitHub pill、描述、★/forks、author；点击 `cx.open_url` 在浏览器打开
- **控制舱跨项目总览（W21）**：`all_requirements` / `all_bugs` 读全库；控制舱升级为跨项目首页：
  待处理 239 / 进行中 20 / 待验证 67 / 阻断发布 5 四 KPI；今日待办 8 条（按 阻断→优先级→更新时间），
  点击跨项目任务打开详情；风险雷达（blocker / >7 天未动 / 没挂版本 / 待验证）；
  项目进度前 8（需求 done/total 进度条，点项目切换）
- **跨项目全局灵感池（W20）**：`all_inspirations` 读全库 `db_inspirations`；功能栏「灵感」页：
  全部 12 / 存储中 10 / 已采纳 1 / 已放弃 1 状态 tab；卡片显示状态、所属项目、来源、日期、正文前 5 行、标签；
  点卡片 → 切到所属项目并打开「灵感」页签
- **知识库文件树 + 双链（W19）**：左列按文件夹分组（BTreeMap 排序、可折叠/展开、文件夹计数、根目录单独一组）；
  Markdown 预览前把 `[[目标]]` / `[[目标|别名]]` 转成 `[别名](#wiki:目标)`（跳过 fenced code），
  `TextView::on_link_click` 解析 `#wiki:` → 匹配 title / 相对路径 / 无扩展名路径 → `open_document`；
  支持 `.md` 相对链接，外部 http(s) 链接交 `cx.open_url`；找不到目标写 stderr
- **代码 Git 统计（W18）**：`ProjectRepo` / `project_repos` 读 `db_project_repos`；概况「代码」页签：
  绑定仓库列表（branch、最近提交、总提交）、近 90 天提交数 / 新增行 / 删除行汇总、13×7 提交热力格；
  通过本机 `git -C <path> log --since=90 days ago --numstat` 只读统计；非 Git 目录显示提示；未绑定仓库有空态
- **甘特图（W17）**：概况「甘特图」页签：月 / 季 / 年窗口切换；版本（plannedAt→releaseAt）、
  需求（创建→完成 updateTime，未完成延伸到今天）、BUG（创建→已验证 updateTime）三类条形；
  按窗口裁剪、最小 1 天宽度、左端按天比例定位；`gantt-range-月/季/年` test ids
- **关联灵感筛选（W16）**：任务页新增「关联灵感」chip，按 `db_inspirations.requirementId` 过滤；FishBone 当前 1 条命中
- **项目分类管理（W16）**：设置 → 项目分类：列出 `db_project_categories`，输入新分类「添加分类」，
  每行可「删除」；`add_project_category` / `delete_project_category` 进 core（删除分类不改已有项目 category 文本）
- **⌘K 全局搜索快捷键（W15）**：macOS `cmd-k` / 其他平台 `ctrl-k` → 打开 `GlobalSearch` 并自动聚焦输入框；
  GPUI key context（root `track_focus` + `key_context("Fishbone")` + `on_action(OpenGlobalSearch)`）；
  注意 GPUI 的 `KeyBinding::new` 不接受 "secondary-k"，需按平台写 `cmd-k`/`ctrl-k`
- **全局搜索（W12）**：项目栏搜索按钮 → `Module::GlobalSearch` 页面；
  在**当前项目**范围内搜索 需求 / BUG（标题、描述、标签、分类、版本）、版本（版本号、notes）、
  灵感（内容、标签）、知识库文档（标题、相对路径）；分组显示计数；
  点击结果：任务 → 打开详情对话框，版本 → 打开版本编辑器，文档 → 打开知识库预览，灵感 → 项目概况·灵感页签
- **版本筛选 / 删除 + 标签搜索（W11）**：版本页新增版本号 chip 行（全部版本 + 当前任务已关联版本，按版本号降序）；
  任务搜索扩展到 **标题 / 描述 / 标签 / 分类 / 版本**；版本编辑对话框左下「删除版本」→ 红色确认框 → `delete_version`
  （解绑需求/BUG 版本快照、删 build/copy），confirm 后两个对话框一起关闭并回到 42 个版本
- **新建发布记录（W10）**：版本页「＋ 新建发布记录」对话框：所属版本 Select、类型（内测/公测/正式）、
  Build 号（默认当前 build 数 +1）、发布日期、更新说明 → `create_version_build` → reload 后在对应版本下出现；
  `buildNumber` 默认取所选版本已有 build 数 +1
- **版本发布记录 / 状态筛选（W9）**：`db_version_builds` 读取并在版本行下展示
  （正式/公测/内测 pill、build 号、说明、发布日期）；状态 tab 全部 / 进行中 / 已发布 / 已废弃 + 计数；
  `VersionBuild` / `version_builds` / `create_version_build` / `delete_version_build` 进 core；
  修复旧库 `buildNumber` 列 INTEGER 亲和性混存数字与 `v0.26.0` 文本导致 `row.get::<String>` 失败的问题（现按 ValueRef 兼容转换）
- **知识库编辑（W8）**：预览右上「编辑」→ `TextareaState` 原文编辑 → 保存直接写回 Vault 的 Markdown 文件，
  刷新文档大小/字符数并回到预览；取消丢弃；编辑前自动按当前内容初始化
- **版本新建 / 编辑（W7）**：版本页「新建版本」+ 点版本行打开编辑对话框；
  版本号（三段数字校验，可带 v）、状态（planning/developing/testing/released/deprecated）、
  计划日期、内容介绍；改名会同步需求/BUG 的 `version` 文本快照，首次标为 released 自动填 `releaseAt`；
  `create_version` / `update_version` / `delete_version` 写入同一 SQLite
- **知识库预览（W6）**：左侧 300px 文档列（标题、相对路径、大小）可点击，
  右侧用 GPUI Kit `TextView::markdown(...).scrollable(true).selectable(true)` 渲染 Markdown；
  顶部显示当前文档路径与字符数；切换项目清空选中；Vault 目录/文档数来自旧端 `vaultRoot` + 文件系统扫描
- **任务筛选（W5）**：状态 chip（全部 + 当前需求/BUG 枚举）、分类 chip（当前列表去重）；
  与搜索、排序叠加（AND），清空筛选一起重置；切换 tab / 项目会清掉筛选
- **新建 / 编辑项目（W4）**：项目栏「新建项目」与详情页「编辑项目」；
  名称、简介、分类、项目目录、支持设备、支持语言、Obsidian Vault；
  创建后自动选中并进入「详情」页
- 版本迭代：版本号降序列表（status pill + 日期 + 首行 notes）
- 知识库：Vault 路径、Markdown 文档数量与文档列表（文件系统实时扫描）

## 已知差距 / 下一步

详见 [docs/PARITY.md](docs/PARITY.md)。当前明确未做或仅做到第一版的部分：

- 全局搜索支持 当前项目 / 全部项目（任务 / 版本 / 灵感跨项目；知识库文档仍只搜当前项目）
- MCP stdio + HTTP 11 tools（7 只读 + 4 写入）已可用（HTTP 为 CLI 模式，GUI 内服务开关 / 凭证管理未做）；自动更新、签名安装包未做
- 甘特图第一版：无日列头 / 状态过滤 / 拖拽 / 任务抽屉
- 收藏：无搜索、详情抽屉、文件夹树、右键移动；发现：仅旧端缓存，不能在线刷新 / 管理规则
- 控制舱：调用记录概况已对齐（明细清单下一步）；跨项目代码页暂无
- 灵感：已支持新建 / 编辑 / 采纳 / 放弃 / 恢复；无月历与关联需求操作
- 知识库：无 PDF / Office / HTML 预览，无 `[[#标题]]` 锚点定位，无附件 / 重命名等文件操作
- 任务：附件 / 来源已只读展示；附件新增/删除、无分页；详情用 Dialog 暂代旧端抽屉
- 项目：.fishbone 标记写入、meta 元信息、清除图标未接；主题未跟随系统；侧栏折叠布局待完善

## W39 交付复核

- 默认（非 driver）构建 `cargo check -p fishbone-app` 通过
- 代码规模：Rust 共 **12,006 行**（`app.rs` 8,439 行 / `fishbone-core` 2,780 行 / tests 564 行 / 其他 223 行）
- 正式库守卫快照：FishBone 60 需求 / 9 BUG / 42 版本 / 26 builds / memory 0 / icon 22494 bytes；
  全库 20 项目 / 364 需求 / 109 BUG（+1 项目与 +1 BUG 来自旧端并行使用）
- 文档链接 / 65 张截图校验通过；`docs/HANDOFF.md` 已包含运行、MCP、验证与差距清单

## W30 回归记录

- `cargo fmt` 完成；`cargo build -p fishbone-app --features driver` **0 warning**
- `cargo test -p fishbone-core`：**13 passed**（2 unit + 11 integration）
- driver 全模块冒烟（任务 → 版本 → 知识库 → 控制舱 → 灵感 → 收藏 → 发现 → 设置 → ⌘K 全局搜索）0 个 `ok:false`
- 正式库守卫：FishBone 仍 60 需求 / 9 BUG / 42 版本 / 26 builds，`memory` 0、`icon` 22494 bytes 未变；全库项目 19→20、BUG 108→109 来自旧端并行使用（新项目「秘要喵」等），未发现 Rust 测试写入标记
- 文档链接检查：README / PARITY 中所有 `docs/screenshots/*.png` 路径存在（共 59 张）

## 许可

沿用旧端的 FishBone Non-Commercial License 1.0（见 `LICENSE`）——**不是** OSI 开源许可。
