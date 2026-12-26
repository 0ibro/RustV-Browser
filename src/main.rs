mod firefox;
mod profile;

use std::env;

fn main() {
    if let Err(error) = run() {
        eprintln!("RustV Browser: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        None => firefox::launch(),
        Some("help") | Some("--help") | Some("-h") => {
            print_help();
            Ok(())
        }
        Some("--version") | Some("-V") => {
            println!("RustV Browser {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("status") => firefox::print_status(),
        Some("launch") => firefox::launch(),
        Some("tune") => {
            let process_count = parse_process_count(&args[1..])?;
            profile::set_content_process_count(process_count)
        }
        Some(command) => Err(format!(
            "Unknown command: {command}. Run 'rustv-browser --help' for usage."
        )),
    }
}

fn parse_process_count(args: &[String]) -> Result<u8, String> {
    let mut process_count = 4_u8;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--processes" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "Missing value after --processes.".to_string())?;
                process_count = value
                    .parse::<u8>()
                    .map_err(|_| "Process count must be a whole number.".to_string())?;
            }
            other => return Err(format!("Unknown tune option: {other}")),
        }
        index += 1;
    }

    if !(2..=8).contains(&process_count) {
        return Err("For this first preset, --processes must be between 2 and 8.".to_string());
    }

    Ok(process_count)
}

fn print_help() {
    println!("RustV Browser {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("A Rust launcher and profile manager for Mozilla Firefox.");
    println!();
    println!("USAGE:");
    println!("  rustv-browser                 Open Firefox");
    println!("  rustv-browser <COMMAND>");
    println!();
    println!("COMMANDS:");
    println!("  status                 Show detected Firefox and profile information");
    println!("  tune [--processes N]   Set the content process preference (default: 4)");
    println!("  launch                 Open Firefox in a new window");
    println!("  help                   Show this help");
    println!();
    println!("The tune command edits only the RustV-managed block in the default profile's user.js.");
}
