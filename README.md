# TUIKusto

[![Build](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml/badge.svg)](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml)
![Crates.io Version](https://img.shields.io/crates/v/tuikusto)

A terminal UI for Azure Data Explorer (Kusto), in the spirit of Kusto.Explorer. The command is `kusto`.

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
kusto
```

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

[MIT](LICENSE)
