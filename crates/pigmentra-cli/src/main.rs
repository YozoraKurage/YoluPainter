//! 実行ファイル `pigmentra-cli`（Windows ではコンソールの実行ファイル）。

fn main() {
    let tokens: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(pigmentra_cli::cli::main_with(tokens));
}
