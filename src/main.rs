mod ast;
mod generator;
mod lexer;
mod parser;
mod semantic;

use std::{env, fs, path::Path, process::ExitCode};

fn print_help() {
    println!("QORVA - Protocol Engineering Language");
    println!();
    println!("Usage:");
    println!("  qorva lex <file.qv>                    Display lexer tokens");
    println!("  qorva parse <file.qv>                  Parse a protocol");
    println!("  qorva check <file.qv>                  Validate a protocol");
    println!("  qorva generate <file.qv> --target rust [--output file.rs]");
    println!("  qorva version                          Display compiler version");
    println!("  qorva help                             Display this message");
}

fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("Could not read '{}': {}", path, error))
}

fn load_program(path: &str) -> Result<ast::Program, String> {
    let source = read_source(path)?;

    let tokens = lexer::lex(&source).map_err(|error| error.to_string())?;

    parser::parse(&tokens).map_err(|error| error.to_string())
}

fn run_lex(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{}", error);
            return ExitCode::FAILURE;
        }
    };

    match lexer::lex(&source) {
        Ok(tokens) => {
            for token in tokens {
                println!(
                    "{:?} at {}:{}",
                    token.kind, token.span.start.line, token.span.start.column
                );
            }

            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", error);
            ExitCode::FAILURE
        }
    }
}

fn run_parse(path: &str) -> ExitCode {
    let program = match load_program(path) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("{}", error);
            return ExitCode::FAILURE;
        }
    };

    println!("Protocol: {}", program.protocol.name);
    println!("Version: {}", program.protocol.version);
    println!("Messages: {}", program.protocol.messages.len());

    for message in &program.protocol.messages {
        println!("\n  Message: {}", message.name);

        for field in &message.fields {
            println!(
                "    Field: {} | Type: {} | ID: {}",
                field.name, field.type_name, field.id
            );
        }
    }

    println!("\nQORVA parsing completed successfully.");

    ExitCode::SUCCESS
}

fn run_check(path: &str) -> ExitCode {
    let program = match load_program(path) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("{}", error);
            return ExitCode::FAILURE;
        }
    };

    match semantic::analyze(&program) {
        Ok(()) => {
            let field_count: usize = program
                .protocol
                .messages
                .iter()
                .map(|message| message.fields.len())
                .sum();

            println!("QORVA validation successful!");
            println!("Protocol: {}", program.protocol.name);
            println!("Version: {}", program.protocol.version);
            println!("Messages: {}", program.protocol.messages.len());
            println!("Fields: {}", field_count);
            println!("Semantic errors: 0");

            ExitCode::SUCCESS
        }
        Err(errors) => {
            eprintln!("QORVA validation failed!");

            for error in &errors {
                eprintln!("  {}", error);
            }

            eprintln!("Total errors: {}", errors.len());

            ExitCode::FAILURE
        }
    }
}

fn run_generate(path: &str, target: &str, output_path: Option<&str>) -> ExitCode {
    if target != "rust" {
        eprintln!("Unsupported target '{}'. Currently supported: rust", target);
        return ExitCode::FAILURE;
    }

    let program = match load_program(path) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("{}", error);
            return ExitCode::FAILURE;
        }
    };

    if let Err(errors) = semantic::analyze(&program) {
        eprintln!("Cannot generate code from an invalid protocol:");

        for error in errors {
            eprintln!("  {}", error);
        }

        return ExitCode::FAILURE;
    }

    let generated = match generator::generate_rust(&program) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{}", error);
            return ExitCode::FAILURE;
        }
    };

    match output_path {
        Some(path) => {
            if let Some(parent) = Path::new(path).parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(error) = fs::create_dir_all(parent) {
                        eprintln!("Could not create output directory: {}", error);
                        return ExitCode::FAILURE;
                    }
                }
            }

            if let Err(error) = fs::write(path, generated.as_bytes()) {
                eprintln!("Could not write '{}': {}", path, error);
                return ExitCode::FAILURE;
            }

            println!("QORVA code generation successful!");
            println!("Protocol: {}", program.protocol.name);
            println!("Target: Rust");
            println!("Output: {}", path);
        }

        None => {
            print!("{}", generated);
        }
    }

    ExitCode::SUCCESS
}

fn run_generate_command(mut args: impl Iterator<Item = String>) -> ExitCode {
    let Some(path) = args.next() else {
        eprintln!("Usage: qorva generate <file.qv> --target rust");
        return ExitCode::FAILURE;
    };

    let mut target: Option<String> = None;
    let mut output: Option<String> = None;

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--target" => {
                let Some(value) = args.next() else {
                    eprintln!("Expected a target after '--target'");
                    return ExitCode::FAILURE;
                };

                target = Some(value);
            }

            "--output" | "-o" => {
                let Some(value) = args.next() else {
                    eprintln!("Expected a path after '{}'", argument);
                    return ExitCode::FAILURE;
                };

                output = Some(value);
            }

            other => {
                eprintln!("Unknown argument '{}'", other);
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(target) = target else {
        eprintln!("Missing required argument '--target rust'");
        return ExitCode::FAILURE;
    };

    run_generate(&path, &target, output.as_deref())
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);

    match args.next().as_deref() {
        Some("lex") => match args.next() {
            Some(path) => run_lex(&path),
            None => {
                eprintln!("Usage: qorva lex <file.qv>");
                ExitCode::FAILURE
            }
        },

        Some("parse") => match args.next() {
            Some(path) => run_parse(&path),
            None => {
                eprintln!("Usage: qorva parse <file.qv>");
                ExitCode::FAILURE
            }
        },

        Some("check") => match args.next() {
            Some(path) => run_check(&path),
            None => {
                eprintln!("Usage: qorva check <file.qv>");
                ExitCode::FAILURE
            }
        },

        Some("generate") => run_generate_command(args),

        Some("version") => {
            println!("QORVA {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }

        Some("help") | Some("--help") | Some("-h") | None => {
            print_help();
            ExitCode::SUCCESS
        }

        Some(command) => {
            eprintln!("Unknown command '{}'", command);
            print_help();
            ExitCode::FAILURE
        }
    }
}
