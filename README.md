# TUIKusto

[![Build](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml/badge.svg)](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml)
![Crates.io Version](https://img.shields.io/crates/v/tuikusto)

A terminal UI for Azure Data Explorer (Kusto), in the spirit of Kusto.Explorer and the Azure Data Explorer extension for VS Code. It browses clusters, databases, tables and columns, runs KQL and pages through the results, all from the keyboard. The command is `kusto`.

![TUIKusto browsing the demo cluster, with a query and its results](images/main.jpg)

## Features

- **Finds your clusters**: every Azure Data Explorer cluster in the subscriptions your `az login` can access shows in the connections tree, down to the columns of each table.
- **KQL editor**: write queries with highlighting and line numbers, and run the one under the cursor with F5, like Kusto.Explorer. Queries are told apart by the blank lines between them.
- **Vim-style modal editing**: normal, insert and visual modes, motions, operators, counts, undo and redo. See [Editing](#editing).
- **Suggestions while typing**: operators after a pipe, tables and functions at the start of a query, and the columns of the tables a query uses.
- **Results grid**: scroll rows and columns, spell out a cell or a whole row as JSON, and switch between result tables or the query stats.
- **Query tabs**: several queries open at once, each in its own database.
- **Export**: copy a cell, or a whole table to paste in a spreadsheet, and save results as CSV or JSON.
- **Picks up where you left off**: the tabs, their queries and the open databases of the last run show again.
- **Try it without Azure**: `kusto --demo` browses a built-in sample cluster and runs sample KQL queries, with no `az login`.
- **Keyboard first, mouse friendly**: Tab between panes, zoom one to full screen, click and scroll.

## Requirements

- Rust 1.88 or later, when installing with `cargo`
- The [Azure CLI](https://learn.microsoft.com/cli/azure/), logged in with `az login`

## Install

### macOS/Linux

```bash
curl -fsSL https://christianhelle.com/tuikusto/install | bash
```

This installs the latest release to `~/.local/bin`. To install somewhere else, or to pin a release:

```bash
curl -fsSL https://christianhelle.com/tuikusto/install | INSTALL_DIR="$HOME/bin" bash
curl -fsSL https://christianhelle.com/tuikusto/install | VERSION="<tag>" bash
```

### Windows PowerShell

```powershell
irm https://christianhelle.com/tuikusto/install.ps1 | iex
```

This installs the latest release to `%LOCALAPPDATA%\Programs\tuikusto`, or to `~\.local\bin` or `~\bin` if one of those already exists, and adds it to your user `PATH`. To install somewhere else, or to pin a release:

```powershell
$install = irm https://christianhelle.com/tuikusto/install.ps1
& ([scriptblock]::Create($install)) -InstallDir "$env:USERPROFILE\bin"
& ([scriptblock]::Create($install)) -Version "<tag>"
```

### Cargo

```bash
cargo install tuikusto
```

This installs the `kusto` command. To build from a clone of this repository, run `cargo install --path .`.

### Release archives

Download a build from [Releases](https://github.com/christianhelle/tuikusto/releases). Archives are available for Linux, macOS and Windows, on x64 and ARM64.

## Usage

```sh
kusto [--subscription <ID>] [--demo]
```

- **Connections** (left): a tree of clusters, databases, and their tables, materialized views, external tables and functions, down to each column and its type. Open a node with Enter or →, close it with ←. Moving to a database, or anything in it, makes the current query tab run its queries there. `i` puts the name of the selected table, column or function into the query, in brackets when it needs them. `r` lists the selected cluster's databases or the selected database's schema again.
- **Query** (top right): the KQL of the current tab, with coloured, numbered lines, edited with Vim keys (see [Editing](#editing)). F5, Ctrl-R or Shift-Enter run the query under the cursor, from the blank line above it to the blank line below, or the text picked in visual mode. Text starting with a dot, such as `.show tables`, runs as a command. Shift-Enter only works in terminals that report it, such as kitty, WezTerm, foot, Ghostty and Warp. Ctrl-Enter and Alt-Enter run it too. Ctrl-S saves the query to a file.
- **Results** (bottom right): the rows the query returned in a grid. Move with the arrows or `h` `j` `k` `l`, `gg` and `G` for the first and last row, `0` and `$` for the first and last column. Enter spells out the selected cell, with `dynamic` values as indented JSON, and `v` the whole row. A query returning several tables shows each in the title, and `[` `]` switch between them. `s` shows what the query cost: its duration, CPU time, memory and how much it scanned. `y` copies the cell, `Y` copies the table as tab separated values to paste in a spreadsheet, and `w` saves it as CSV, or as JSON for a file name ending in `.json`. A query that fails shows why in a dialog.
- **Query tabs**: Ctrl-T opens a new tab running in the same database, Ctrl-W closes it, and Alt-← Alt-→ or Ctrl-PgUp Ctrl-PgDn move between tabs. The tab bar shows the cluster and database of each, or the file it was saved to.

Tab and Shift-Tab move between the connections, query and results, Ctrl-B hides or shows the connections, `z` zooms the focused pane to fill the screen, `?` shows every key and `q` or Ctrl-Q quits.

The mouse works too. Click a pane to focus it, or a row to select it, and click a selected node again to open or close it. The wheel scrolls the pane under the mouse.

tuikusto starts where the last run left off: its query tabs, and the databases that were open, show again while the clusters are listed. The clusters and the session are saved in `%LOCALAPPDATA%\tuikusto` on Windows, `~/Library/Caches/tuikusto` on macOS and `~/.cache/tuikusto` on Linux. Delete the `session*.json` files there to start afresh.

### Editing

The query editor edits text like Vim. It starts in normal mode, and the status line and the pane title show the mode in colour: blue for normal, green for insert and magenta for visual. The cursor is a block in normal mode and a bar in insert mode, in terminals that can change it.

- **Insert mode**: `i` `a` `I` `A` `o` `O` start typing, and Esc goes back to normal mode.
- **Moving**: `h` `j` `k` `l` and the arrows, `w` `b` `e` by words, `0` `^` `$` within the line, `gg` `G` to the first or last line, Ctrl-D Ctrl-U by half a page, and PgUp PgDn by a page. A count before a motion repeats it, as in `3j`.
- **Changing**: `x` `X` `D` `C` `J` `r`, and the operators `d` `c` `y` with a motion (`dw`, `c$`, `y2j`), doubled for whole lines (`dd`, `cc`, `yy`), or with `iw` for the word under the cursor (`ciw`). `p` and `P` put back what was deleted or yanked. `u` undoes. Ctrl-R runs the query rather than redoing.
- **Visual mode**: `v` picks characters and `V` whole lines, then `y` `d` `x` or `c` act on them, or F5 runs them.
- **Suggestions**: typing `| ` after a table offers the tabular operators, and Ctrl-Space or Ctrl-N in insert mode offers what fits at the cursor: tables and functions at the start of a query, and otherwise the columns of the tables it uses and common functions. ↑ ↓ pick one, Tab or Enter take it, and Esc closes them.

The line numbers read relative to the cursor, as Vim's hybrid numbers do. Yanked text is copied to the clipboard as well.

## Authentication

Clusters are found through Azure Resource Manager, using your `az login` identity. Clusters come from every subscription you can access; add `--subscription <ID>` to list just one. Queries run with an Entra ID token for each cluster, from the same identity.

Without `--demo`, only clusters Resource Manager lists show in the tree, so clusters in other tenants, the public `help.kusto.windows.net` samples cluster and Microsoft Fabric Eventhouses do not appear.

## Demo

`kusto --demo` opens a built-in sample cluster instead of Azure, so you can try the app without `az login`. It lists `Samples` and `ContosoSales` with their tables, views and functions, and starts on a sample query. It answers a subset of KQL: `take`, `count`, `project`, `where`, `summarize`, `order by`, `top` and `distinct`, plus `.show databases`, `.show tables` and `.show database ... schema as json`. Operators the demo does not know are skipped, and nothing is sent anywhere. The demo does not read or write your saved session.

![The stats tab of a demo query](images/stats.jpg)

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

- Azure access: `arm.rs` lists clusters through Resource Manager and `kusto.rs` runs queries and commands over the Kusto REST API. Both are kept thin, and `testing.rs` has in-memory fakes of them for tests. To check `kusto.rs` against a real cluster, run `KUSTO_TEST_CLUSTER=https://<cluster>.kusto.windows.net cargo test -- --ignored` after `az login`.
- The terminal UI: keys and finished background work go through `state::update`, which returns the work to start next, so it is tested without a terminal.

## License

[MIT](LICENSE)
