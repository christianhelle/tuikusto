#[allow(dead_code)]
mod arm;
#[allow(dead_code)]
mod cache;
#[allow(dead_code)]
mod clipboard;
#[allow(dead_code)]
mod complete;
#[allow(dead_code)]
mod credential;
#[allow(dead_code)] // Used once the query editor is drawn
mod editor;
#[allow(dead_code)]
mod effects;
#[allow(dead_code)]
mod export;
#[allow(dead_code)]
mod grid;
#[allow(dead_code)]
mod kql;
#[allow(dead_code)]
mod kusto;
#[allow(dead_code)]
mod management;
#[allow(dead_code)]
mod schema;
#[allow(dead_code)]
mod state;
#[cfg(test)]
mod testing;
#[allow(dead_code)]
mod tree;
#[allow(dead_code)]
mod ui;
#[allow(dead_code)]
mod vim;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "kusto",
    version,
    about = "Terminal user interface for Azure Data Explorer (Kusto)"
)]
struct Args {}

fn main() {
    let _args = Args::parse();
}
