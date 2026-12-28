//! `slothspace-mcp` CLI 入口（local stdio MCP Server，ADR-009）。

use std::io;
use std::process::ExitCode;

use slothspace_mcp::config::{help_text, parse_cli_args, resolve_config, CliAction};
use slothspace_mcp::protocol::serve_stdio;
use slothspace_mcp::service::McpStorageService;

fn main() -> ExitCode {
    match parse_cli_args(std::env::args().skip(1)) {
        Ok(CliAction::PrintHelp) => {
            print!("{}", help_text());
            ExitCode::SUCCESS
        }
        Ok(CliAction::PrintVersion) => {
            println!("slothspace-mcp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(CliAction::Run(options)) => {
            let config = match resolve_config(options) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("slothspace-mcp configuration error: {error}");
                    return ExitCode::from(2);
                }
            };
            let mut service = McpStorageService::new(config);
            let stdin = io::stdin();
            let stdout = io::stdout();
            if let Err(error) = serve_stdio(&mut service, stdin.lock(), stdout.lock()) {
                eprintln!("slothspace-mcp stdio error: {error}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("slothspace-mcp argument error: {error}");
            ExitCode::from(2)
        }
    }
}
