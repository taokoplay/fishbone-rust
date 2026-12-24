# FishBone Rust — 交付说明（W38）

> 以旧 Electron 端 `../desktop-client` 为对照的 Rust + GPUI Kit 原生重写。
> 两套客户端并存并读取同一个 `fishbone.sqlite`；新端默认不自动写入正式库，
> 所有写入验证都在 `/tmp` 的 SQLite / Vault 副本上完成。

## 快速开始

```sh
cd /Users/xutaoyu/CodeSource/BoneProject/FishBone/fishbone-rust
cargo run -p fishbone-app                              # GPUI 桌面端
cargo test -p fishbone-core                            # 2 unit + 3 mcp + 12 integration = 17 passed
cargo fmt --check
cargo build -p fishbone-app --features driver          # 自动化 driver（0 warning）

# 截图 / 点击（stdin 一行一命令）
FISHBONE_DB=/tmp/fb-test.sqlite GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1440x940 \
  cargo run -q -p fishbone-app --features driver < /tmp/script.txt
```

写入验证前先复制数据库，永远不要拿正式库当测试数据：

```sh
sqlite3 "$HOME/Library/Application Support/FishBone/fishbone.sqlite" ".backup /tmp/fb-test.sqlite"
```

## MCP 服务（W32–W35）

```sh
# stdio（newline-delimited JSON-RPC 2.0）
FISHBONE_DB=/tmp/fb-test.sqlite ./target/debug/fishbone --mcp-stdio

# HTTP（streamable HTTP，POST /mcp，Bearer）
FISHBONE_DB=/tmp/fb-test.sqlite ./target/debug/fishbone --mcp-http 47822
# Bearer 取旧端 mcp.json 的 http.keys[].token，或设置 FISHBONE_MCP_TOKEN
```

11 tools：7 只读（list_projects / get_project_context / list_requirements / list_bugs /
list_versions / list_documents / read_document）+ 4 写入（create_requirement / create_bug /
update_task_status / create_version）。HTTP 无 / 错 token → 401；通知 → 202。
GUI 内服务开关、凭证增删、技能管理仍未迁移。

## 已实现范围（W0–W37）

| 区域 | 已实现（摘要） |
|---|---|
| 外壳 | TitleBar 40px、60px 功能栏、252px 项目栏、侧栏折叠、明暗主题、真实项目图标（W25/W28）、删除项目（W26） |
| 控制舱 | 跨项目 KPI 239/20/67/5、今日待办 8 条（跨项目打开详情）、风险雷达、项目进度前 8（W21） |
| 项目概况 | 数据 KPI + 趋势图、灵感、详情、项目记忆编辑（W13）、甘特图月/季/年（W17）、代码 Git 统计（W18） |
| 任务 | 需求/BUG 列表、搜索/排序/状态/分类/版本/关联灵感筛选、新建/编辑/删除、来源与附件只读展示（W31） |
| 版本 | 新建/编辑/删除、状态 tab、发布记录展示与新建（W9–W11） |
| 知识库 | 文件树折叠、Markdown 预览/编辑保存、`[[双链]]`、反向链接、大纲标题滚动定位（W6–W29） |
| 全局搜索 | 当前/全部项目范围切换、⌘K 自动聚焦、跨项目任务/版本/灵感跳转（W12/W15/W37） |
| 全局模块 | 灵感池（新建/编辑/采纳/放弃/恢复，W20/W34/W36）、收藏（167 素材缩略图 + 分页，W23）、发现（12 条缓存，W22） |
| 设置 | 9 项导航全部有内容：通用/外观/存储/项目分类、MCP 只读、知识库权限只读、发现规则、更新、关于（W14–W27） |
| MCP | stdio + HTTP，11 tools（W32–W35） |

逐项对照见 [PARITY.md](PARITY.md)，完整截图见 [screenshots/](screenshots/)（65 张）。

## 关键文件

```
crates/fishbone-core/src/
  db.rs        SQLite 读写（项目/任务/版本/灵感/收藏/权限/聚合查询）
  model.rs     领域模型（Project/TaskItem/VersionItem/VersionBuild/...）
  stats.rs     趋势/完成统计
  vault.rs     Vault Markdown 扫描
  version.rs   版本号规范化与比较
  mcp.rs       MCP stdio + HTTP、11 tools
crates/fishbone-app/src/
  main.rs      窗口 / 快捷键 / --mcp-stdio / --mcp-http
  app.rs       GPUI 界面与交互（所有模块）
  theme.rs     旧 CSS token → light/dark Palette
  widgets.rs   图标、头像、pill、spark bars 等
crates/fishbone-core/tests/
  task_writes.rs   12 条写入回归（真实 schema fixture）
  mcp.rs           3 条 MCP 协议回归
  fixtures/schema.sql
docs/
  PARITY.md    逐项对齐清单 + W0–W38 验证记录
  HANDOFF.md   本文件
  screenshots/ 65 张真实 driver 截图
```

## W38 最终回归

- `cargo fmt --check` 通过；`cargo build -p fishbone-app --features driver` 0 warning
- `cargo test --workspace`：**17 passed**（0 app + 2 unit + 3 mcp + 12 integration）
- driver 全模块冒烟：任务 → 知识库（打开项目总览）→ 控制舱 → 灵感 → 收藏 → 发现 →
  设置（MCP/存储/权限/发现规则/关于）→ ⌘K → 全部项目搜索「收藏」；**0 个 `ok:false`**
- 给 `project_subnav` 补 `test_support()`（`subnav-tasks` / `subnav-knowledge` 等），回归脚本不再依赖坐标
- 正式库守卫：FishBone 仍 60 需求 / 9 BUG / 42 版本 / 26 builds，`memory` 0、`icon` 22494 bytes；
  全库项目 19→20、BUG 108→109 来自旧端并行使用（新项目「秘要喵」等），未发现 Rust 测试写入标记
- 文档检查：README / PARITY 引用的截图全部存在（65 张）

## W39 交付复核

- 默认（非 driver）`cargo check -p fishbone-app` 通过
- Rust 共 12,006 行：app.rs 8,439 / fishbone-core 2,780 / tests 564 / 其他 223
- 正式库最终快照：FishBone 60 需求 / 9 BUG / 42 版本 / 26 builds / memory 0 / icon 22494；
  全库 20 项目 / 364 需求 / 109 BUG（+1 项目、+1 BUG 来自旧端并行使用）
- 文档链接与 65 张截图校验通过

## 已知差距 / 下一步

- MCP：GUI 内服务开关、凭证/技能管理、旧端其余写工具
- 灵感：月历视图、关联需求操作
- 任务：附件新增/删除、来源编辑、分页；详情仍用 Dialog 暂代旧端抽屉
- 知识库：PDF/Office/HTML 预览、`[[#标题]]` 锚点、附件/重命名等文件操作
- 甘特图：日列头 / 状态过滤 / 拖拽 / 任务抽屉
- 收藏：搜索、详情抽屉、文件夹树、右键移动；发现：在线刷新、规则管理
- 项目：`.fishbone` 标记写入、meta 元信息、清除图标；主题跟随系统；侧栏折叠布局
- 自动更新、签名/安装包（MAS 等）；多语言界面
