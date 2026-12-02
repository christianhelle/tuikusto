# TUIKusto

[![Build](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml/badge.svg)](https://github.com/christianhelle/tuikusto/actions/workflows/build.yml)
![Crates.io Version](https://img.shields.io/crates/v/tuikusto)

A terminal UI for Azure Data Explorer (Kusto), in the spirit of Kusto.Explorer. The command is `kusto`.

## Requirements

- Rust 1.88 or later, when installing with `cargo`
- The [Azure CLI](https://learn.microsoft.com/cli/azure/), logged in with `az login`

## Install

### Cargo

```bash
cargo install tuikusto
```

This installs the `kusto` command. To build from a clone of this repository, run `cargo install --path .`.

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
