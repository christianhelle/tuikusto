# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- `--demo` mode with a built-in sample cluster, databases and KQL data, to try tuikusto without an Azure login.

### Fixed

- Characters typed with AltGr, such as `|` on a Nordic keyboard, appear in the query editor instead of being dropped.
- The Windows install script stops and says why when it cannot find or download a release, rather than reporting the install as complete.

## [0.1.0] - 2026-12-02

First release of TUIKusto, a terminal UI for Azure Data Explorer.

### Added

- Connections tree listing every Azure Data Explorer cluster across all subscriptions, with databases, tables, materialized views, external tables, functions and the columns of each.
- KQL editor with coloured, numbered lines and Vim keys: normal, insert and visual modes, motions, operators, counts and undo.
- Run the query under the cursor, or the picked text, with F5, Ctrl-R or Shift-Enter, and control commands such as `.show tables`.
- Results grid scrolled by rows and columns, with the selected cell or row spelled out as JSON, a tab for each result table and the query stats.
- Query tabs, each running in its own database, opened with Ctrl-T and closed with Ctrl-W.
- Suggestions while typing: operators after a pipe, tables and functions, and the columns of the tables in the query.
- Copy a cell or a whole table to the clipboard, save results as CSV or JSON, and save the query to a file.
- Start where the last run left off: the query tabs and the open databases show again, and the cached cluster list shows at once.
- Mouse support: click to pick a pane or row, and scroll with the wheel.
- Release builds for Linux, macOS and Windows on x64 and ARM64, and install scripts for each.

[0.1.0]: https://github.com/christianhelle/tuikusto/releases/tag/0.1.0
