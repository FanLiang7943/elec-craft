# ⚡ elec-craft

[![CI](https://github.com/FanLiang7943/elec-craft/actions/workflows/ci.yml/badge.svg)](https://github.com/FanLiang7943/elec-craft/actions/workflows/ci.yml)
[![license](https://img.shields.io/github/license/FanLiang7943/elec-craft)](./LICENSE)

[English](./README.md) | **简体中文**

> 纯 Rust 编写的电气 CAD：原理图、端子图、线缆清单、BOM 共用一份工程数据。

很多电气项目里，原理图、端子图和线缆清单是几份独立的文件，靠人工保持一致，改了一处，其他地方常常漏改。**elec-craft 只维护一份工程数据模型，所有图纸和报表都是它的视图。**改设备代号、移动端子、换线缆芯线，所有视图同时更新。

- **一份数据，多种视图**：原理图、端子图、接线表、线缆清单、BOM 都由同一套设备、引脚、端子、线缆和连接生成。
- **遵循标准**：参考标识按 IEC 81346 / GB/T 5094（`=功能 +位置 -产品`）生成；符号按 GB/T 4728 风格绘制；触点按 IEC 60947 自动编号（13/14、21/22……）。
- **电位自动计算**：电气网络根据连接、端子短接和线缆芯线自动得出，不用手工维护。
- **一切修改皆命令**：撤销/重做、批量修改、多用户同步都经过同一个命令层。
- **原生、快速**：纯 Rust 桌面客户端（egui + wgpu），原理图画布由 GPU 渲染，并以 CPU 参考渲染器做像素级对照测试。
- **导出常用格式**：Excel、PDF（图页 1:1 输出、带书签）、CSV，以及 Visio（.vsdx）——在 Visio 中打开就是可编辑的普通图纸，导出时无需安装 Visio。
- **单机或团队**：本地 SQLite 文件；或服务端 + MySQL 8.0+，支持角色权限、图页锁定和变更实时推送。

```
            ┌──────────────────── 一份工程数据 ─────────────────────┐
            │ 结构（= + -）· 设备 · 引脚 · 端子 ·                   │
            │ 线缆 · 芯线 · 连接 → 电位（自动计算）                 │
            └───────┬───────────┬───────────┬───────────┬───────────┘
                    ▼           ▼           ▼           ▼
                 原理图       端子图      工作表       报表
                                        （批量编辑）  Excel · PDF · CSV · Visio
```

## 功能

| 领域 | 内容 |
|---|---|
| 项目与结构 | 按 IEC 81346 / GB/T 5094 的功能（=）、位置（+）、产品（-）结构；参考标识自动生成 |
| 设备 | 设备、型号（物料）及引脚模板、连接点、可扩展属性 |
| 端子 | 端子排、端子、短接组、自动编号、端子自动分配 |
| 线缆 | 线缆型号、线缆、芯线分配 |
| 连接与电位 | 连接点之间的连接；电位（电气网络）自动计算与命名 |
| 原理图 | 多页图纸、符号放置、连线、自动编号、跨页引用、主符号与触点映像、符号编辑器；按 1:1 比例导出 PDF（带书签） |
| 工作表 | 设备、端子、线缆、连接的表格视图：筛选、多选、批量填充与查找替换（一次撤销）、复制到 Excel |
| 报表 | 端子图、接线表、线缆清单、BOM；导出 Excel / PDF / CSV |
| Visio 导出 | 原理图、端子图、线缆图导出为 .vsdx：符号为主控形状，连线粘附在连接点上，形状带参考标识、型号等形状数据 |
| 多用户 | 服务端、用户与角色（只读 / 编辑 / 管理员）、图页锁定、变更实时推送 |
| 存储 | SQLite（本地单用户）、MySQL 8.0+ |
| 界面 | 界面文字全部写在 Fluent 资源文件中；当前为英文，增加中文只需补充资源文件，无需改代码 |

## 快速开始

需要 Rust 工具链（[rustup](https://rustup.rs)）；具体版本由 `rust-toolchain.toml` 固定，会自动安装。

```sh
git clone https://github.com/FanLiang7943/elec-craft.git
cd elec-craft
cargo build --release

# 生成一个演示项目（60 个设备、40 个符号）并打开
./target/release/ec-cli demo DEMO --name "Demo plant" --devices 60 --symbols 40 --db demo.ecdb
./target/release/ec-app --db demo.ecdb --project DEMO
```

也可以直接启动 `ec-app`，在起始页新建项目。

| 程序 | 说明 |
|---|---|
| `ec-app` | 桌面客户端 |
| `ec-cli` | 命令行工具：涵盖全部建模操作、报表和导出，适合脚本与批处理 |
| `ec-server` | 多用户服务端 |

### 命令行示例

```sh
ec-cli --db plant.ecdb report terminals -o terminals.xlsx   # 端子图导出为 Excel
ec-cli --db plant.ecdb export pdf -o sheets.pdf             # 全部原理图导出为 PDF
ec-cli --db plant.ecdb export visio -o plant.vsdx           # 原理图、端子图、线缆图导出为 Visio
ec-cli --db plant.ecdb check                                # 一致性检查
```

### 多用户

```sh
ec-server --db server.ecdb user add admin --role admin      # 密码从标准输入读取
ec-server --db server.ecdb serve --listen 127.0.0.1:7878
ec-app --server http://127.0.0.1:7878 --user admin
```

### MySQL

使用 `--db mysql` 时，连接地址从环境变量 `EC_MYSQL_URL` 或当前目录下的 `mysql.url` 文件读取，格式为 `mysql://用户名:密码@主机:端口/数据库名`。`mysql.url` 和 `mysql-test.url` 已在 `.gitignore` 中。**不要把数据库凭据提交到仓库，也不要写在命令行参数里。**

## 环境要求

- Windows 10/11 x64 或 Linux x86_64
- 显卡：支持 Vulkan、DX12、Metal 或 OpenGL（无可用显卡时使用 CPU 渲染）
- 中文字体：显示中文和在 PDF 中嵌入中文时需要；找不到时可用环境变量 `EC_CJK_FONT` 指定字体文件
- MySQL 8.0+（可选）

## 架构

工作区按严格的分层拆分为多个 crate，只允许上层依赖下层，由 `cargo xtask check-layers` 在 CI 中强制检查。

```
elec-craft/
├── crates/          库（L0–L5）
│   ├── ec-core          ID、错误类型、可本地化消息
│   ├── ec-i18n          Fluent 界面文字加载
│   ├── ec-model         领域对象与内存模型
│   ├── ec-symbol        符号库格式
│   ├── ec-rules         参考标识、自动编号、电位计算、端子分配、一致性检查
│   ├── ec-schematic     图纸几何、跨页引用、命中检测
│   ├── ec-command       命令、撤销/重做
│   ├── ec-render        与后端无关的绘制图元
│   ├── ec-render-cpu    CPU 参考渲染器
│   ├── ec-render-wgpu   GPU 渲染器
│   ├── ec-report        报表生成与 Excel / PDF / CSV 输出；原理图 PDF
│   ├── ec-worksheet     工作表数据与批量编辑命令生成
│   ├── ec-io-visio      Visio（.vsdx）导出
│   ├── ec-store         存储接口与一致性测试套件
│   ├── ec-store-sql     SQL 存储公共实现
│   ├── ec-store-sqlite  SQLite 存储
│   ├── ec-store-mysql   MySQL 存储
│   ├── ec-protocol      客户端/服务端接口数据结构
│   └── ec-client        客户端会话与同步
├── apps/            可执行程序（L6）：ec-app、ec-cli、ec-server
├── xtask/           构建与检查脚本
└── tests/fixtures/  测试数据与金样文件
```

- 核心库（L0–L3）为纯 Rust、同步、无 IO，禁止 `unsafe` 和异步运行时。
- 所有对模型的修改都通过命令完成，命令同时支撑撤销/重做、操作日志和多用户同步。
- 业务逻辑不写进数据库：不用存储过程、触发器和数据库专有语法。新增数据库只需实现存储接口并通过一致性测试套件。

## 路线图

| 阶段 | 状态 |
|---|---|
| 核心模型、规则与存储（SQLite、MySQL） | ✅ 已完成 |
| 原理图编辑器（符号、连线、跨页引用、触点映像） | ✅ 已完成 |
| 端子、线缆、报表（Excel / PDF / CSV）、Visio 导出 | ✅ 已完成 |
| C/S 多用户 | ✅ 已完成 |
| 工作表批量编辑、原理图 PDF | ✅ 已完成 |
| 中文界面资源 | 计划中 |
| 从其他工具导入数据（Excel 等交换格式） | 计划中 |
| 跨项目物料库、项目与报表模板 | 计划中 |
| 更多数据库（达梦、人大金仓、openGauss）与操作系统（麒麟、统信 UOS、aarch64） | 计划中 |

## 开发

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask check-layers
```

- 不配置测试数据库时，MySQL 存储测试会被跳过。如需运行，在 `EC_MYSQL_TEST_URL` 或 `mysql-test.url` 中配置测试库，库名必须以 `_test` 结尾（测试会清空该库）。
- 报表金样文件位于 `tests/fixtures/reports/`。设置 `EC_UPDATE_GOLDEN=1` 运行测试可重新生成，生成后须人工核对。
- 代码中不硬编码界面文字，全部写在 `locales/*/*.ftl` 中。
- 提交信息采用 [Conventional Commits](https://www.conventionalcommits.org) 格式；新增依赖须说明理由，许可证限于 MIT / Apache-2.0 / BSD 等宽松许可证。

## 许可证

[Apache-2.0](./LICENSE)
