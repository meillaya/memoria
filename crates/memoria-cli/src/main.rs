//! Development CLI binary; the product binary `memoria` (memoria-app) embeds
//! this same command dispatch.
#![forbid(unsafe_code)]

fn main() {
    let code = memoria_cli::run_cli(std::env::args());
    std::process::exit(code);
}
