use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let mut data_dir = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = args.next().map(PathBuf::from);
            }
            "--help" | "-h" => {
                println!(
                    "rustlabs-mcp [--data-dir PATH]\n\n\
                     MCP stdio server for RustLabs themes. Writes only validated theme JSON.\n\
                     Default data dir: {}",
                    rustlabs_mcp::default_data_dir().display()
                );
                return Ok(());
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let server =
        rustlabs_mcp::McpServer::new(data_dir.unwrap_or_else(rustlabs_mcp::default_data_dir));
    server.serve_stdio()
}
