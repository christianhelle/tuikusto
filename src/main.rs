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
