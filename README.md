# ⚡ elec-craft

[![CI](https://github.com/FanLiang7943/elec-craft/actions/workflows/ci.yml/badge.svg)](https://github.com/FanLiang7943/elec-craft/actions/workflows/ci.yml)
[![license](https://img.shields.io/github/license/FanLiang7943/elec-craft)](./LICENSE)

**English** | [简体中文](./README.zh-CN.md)

> Electrical CAD in pure Rust: one data model behind every schematic, terminal diagram, cable list and BOM.

In many electrical projects the schematic says one thing, the terminal plan another, and the cable list a third, because they are separate files kept in sync by hand. **elec-craft keeps one engineering data model, and every drawing and report is a view of it.** Rename a device, move a terminal or re-route a cable core, and every view shows the change.

- **One model, many views.** Schematics, terminal diagrams, wiring lists, cable lists and BOMs are generated from the same devices, pins, terminals, cables and connections.
- **Standards first.** Reference designations follow IEC 81346 / GB/T 5094 (`=function +location -product`); symbols are drawn in GB/T 4728 style; contact numbering follows IEC 60947 (13/14, 21/22, …).
- **Potentials are computed, not typed.** Electrical nets follow the connections, terminal bridges and cable cores automatically.
- **Every change is a command.** Undo/redo, batch edits and multi-user sync all go through the same command layer.
- **Native and fast.** A pure-Rust desktop client (egui + wgpu) with a GPU-rendered schematic canvas and a CPU reference renderer that the GPU output is tested against.
- **Exports what people actually use.** Excel, PDF (1:1 sheets with bookmarks), CSV and Visio (.vsdx) files that open as normal, editable Visio drawings. No Visio installation is needed.
- **Single user or team.** Local SQLite file, or a server with MySQL 8.0+, roles, sheet locking and live change notifications.

```
            ┌──────────────── one engineering model ────────────────┐
            │ structure (= + -) · devices · pins · terminals ·      │
            │ cables · cores · connections → potentials (computed)  │
            └───────┬───────────┬───────────┬───────────┬───────────┘
                    ▼           ▼           ▼           ▼
               schematic    terminal     worksheet    reports
               sheets       diagrams     (batch edit) Excel · PDF · CSV · Visio
```

## Features

| Area | Content |
|---|---|
| Projects and structure | Function (=), location (+) and product (-) structure per IEC 81346 / GB/T 5094; automatic reference designations |
| Devices | Devices, articles (part numbers) with pin templates, pins, extensible attributes |
| Terminals | Terminal strips, terminals, bridge groups, automatic numbering, automatic terminal allocation |
| Cables | Cable types, cables, core assignment |
| Connections and potentials | Connections between pins; automatic calculation and naming of potentials (electrical nets) |
| Schematics | Multiple sheets, symbol placement, wires, automatic numbering, cross-sheet references, main symbols and contact images, symbol editor; 1:1 PDF export with bookmarks |
| Worksheet | Table view of devices, terminals, cables and connections: filtering, multi-selection, batch fill and find/replace (undone in one step), copy to Excel |
| Reports | Terminal diagram, wiring list, cable list, BOM; export to Excel / PDF / CSV |
| Visio export | Schematic sheets, terminal diagrams and cable diagrams as .vsdx: symbols are masters, wires are connectors glued to connection points, shapes carry Shape Data (designation, article, …) |
| Multi-user | Server, users and roles (viewer / editor / admin), sheet locking, live change notifications |
| Storage | SQLite (local, single user), MySQL 8.0+ |
| User interface | All UI text lives in Fluent resource files; English today, Chinese can be added as resource files without code changes |

## Quick start

Requires the Rust toolchain ([rustup](https://rustup.rs)); the exact version is pinned in `rust-toolchain.toml` and installed automatically.

```sh
git clone https://github.com/FanLiang7943/elec-craft.git
cd elec-craft
cargo build --release

# Generate a demo project (60 devices, 40 symbols) and open it
./target/release/ec-cli demo DEMO --name "Demo plant" --devices 60 --symbols 40 --db demo.ecdb
./target/release/ec-app --db demo.ecdb --project DEMO
```

Or start `ec-app` without options and create a project from the start page.

| Program | Purpose |
|---|---|
| `ec-app` | Desktop client |
| `ec-cli` | Command-line tool: every modelling operation, reports and exports, for scripts and batch jobs |
| `ec-server` | Multi-user server |

### Command line examples

```sh
ec-cli --db plant.ecdb report terminals -o terminals.xlsx   # terminal diagram as Excel
ec-cli --db plant.ecdb export pdf -o sheets.pdf             # all schematic sheets as PDF
ec-cli --db plant.ecdb export visio -o plant.vsdx           # sheets, terminals and cables as Visio
ec-cli --db plant.ecdb check                                # consistency check
```

### Multi-user

```sh
ec-server --db server.ecdb user add admin --role admin      # password is read from standard input
ec-server --db server.ecdb serve --listen 127.0.0.1:7878
ec-app --server http://127.0.0.1:7878 --user admin
```

### MySQL

With `--db mysql`, the connection URL is read from the environment variable `EC_MYSQL_URL` or from the file `mysql.url` in the current directory, in the form `mysql://user:password@host:port/database`. Both `mysql.url` and `mysql-test.url` are in `.gitignore`. **Never commit database credentials or pass them as command-line arguments.**

## Requirements

- Windows 10/11 x64 or Linux x86_64
- Graphics: Vulkan, DX12, Metal or OpenGL (falls back to CPU rendering without a usable GPU)
- CJK font: needed to display Chinese text and to embed it in PDF files; set `EC_CJK_FONT` to a font file if none is found
- MySQL 8.0+ (optional)

## Architecture

The workspace is split into strictly layered crates. Higher layers may depend only on lower ones, which `cargo xtask check-layers` enforces in CI.

```
elec-craft/
├── crates/          libraries (layers L0–L5)
│   ├── ec-core          IDs, error types, localizable messages
│   ├── ec-i18n          Fluent UI text loading
│   ├── ec-model         domain objects and in-memory model
│   ├── ec-symbol        symbol library format
│   ├── ec-rules         designations, numbering, potentials, terminal allocation, checks
│   ├── ec-schematic     sheet geometry, cross-references, hit testing
│   ├── ec-command       commands, undo/redo
│   ├── ec-render        backend-independent drawing primitives
│   ├── ec-render-cpu    CPU reference renderer
│   ├── ec-render-wgpu   GPU renderer
│   ├── ec-report        reports and Excel / PDF / CSV output; schematic PDF
│   ├── ec-worksheet     worksheet data and batch-edit command generation
│   ├── ec-io-visio      Visio (.vsdx) export
│   ├── ec-store         storage interface and conformance test suite
│   ├── ec-store-sql     shared SQL storage code
│   ├── ec-store-sqlite  SQLite storage
│   ├── ec-store-mysql   MySQL storage
│   ├── ec-protocol      client/server data structures
│   └── ec-client        client session and synchronization
├── apps/            programs (layer L6): ec-app, ec-cli, ec-server
├── xtask/           build and check scripts
└── tests/fixtures/  test data and golden files
```

- The core libraries (L0–L3) are pure, synchronous Rust without IO; `unsafe` code and async runtimes are not allowed.
- Every change to the model is a command; commands provide undo/redo, the change log and multi-user synchronization.
- Business logic never lives in the database: no stored procedures, triggers or vendor-specific SQL, so new database backends only implement the storage interface and pass its conformance suite.

## Roadmap

| Stage | Status |
|---|---|
| Core model, rules and storage (SQLite, MySQL) | ✅ Done |
| Schematic editor (symbols, wires, cross-references, contact images) | ✅ Done |
| Terminals, cables, reports (Excel / PDF / CSV), Visio export | ✅ Done |
| Client/server multi-user | ✅ Done |
| Worksheet batch editing, schematic PDF | ✅ Done |
| Chinese UI resources | Planned |
| Data import from other tools (Excel exchange formats) | Planned |
| Cross-project parts catalogue, project and report templates | Planned |
| More databases (DM, KingbaseES, openGauss) and Linux distributions (Kylin, UOS, aarch64) | Planned |

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask check-layers
```

- The MySQL storage tests are skipped unless a test database is configured in `EC_MYSQL_TEST_URL` or `mysql-test.url`. Its name must end with `_test`, because the tests empty it.
- Report golden files are in `tests/fixtures/reports/`. Run the tests with `EC_UPDATE_GOLDEN=1` to regenerate them, then review the result by hand.
- No UI text is hard-coded; all of it lives in `locales/*/*.ftl`.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org). New dependencies need a stated reason and a permissive license (MIT / Apache-2.0 / BSD).

## License

[Apache-2.0](./LICENSE)
