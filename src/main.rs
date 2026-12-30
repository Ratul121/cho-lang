//! cho-lang CLI: `cho build | run | check`

use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::Instant;

use cho::codegen::Target;
use cho::diag::DiagMode;
use cho::{compile_file_to_binary, CompileOptions};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_help();
        return;
    }
    if matches!(args[0].as_str(), "-V" | "--version" | "version") {
        println!("cho-lang 0.1.0 (from-scratch x86-64 native compiler)");
        return;
    }

    let cmd = args[0].as_str();
    let rest = &args[1..];

    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut opts = CompileOptions::default();

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                if i >= rest.len() {
                    eprintln!("error: '-o' er por output path dao!");
                    process::exit(1);
                }
                output = Some(PathBuf::from(&rest[i]));
            }
            "--target" => {
                i += 1;
                if i >= rest.len() {
                    eprintln!("error: '--target' er por target name dao (macos-x64 | linux-x64)");
                    process::exit(1);
                }
                match Target::parse(&rest[i]) {
                    Some(t) => opts.target = t,
                    None => {
                        eprintln!("error: unknown target '{}' (use macos-x64 or linux-x64)", rest[i]);
                        process::exit(1);
                    }
                }
            }
            "--serious" => opts.diag_mode = DiagMode::Serious,
            "--dump-ast" => opts.dump_ast = true,
            "--dump-ir" => opts.dump_ir = true,
            "--dump-hex" => opts.dump_hex = true,
            "--keep-obj" => opts.keep_obj = true,
            "--emit-obj" => opts.emit_obj_only = true,
            "--standalone" => opts.standalone = true,
            "-l" => {
                i += 1;
                if i >= rest.len() {
                    eprintln!("error: '-l' er por library nam dao (e.g. -l sqlite3)");
                    process::exit(1);
                }
                opts.link_libs.push(rest[i].clone());
            }
            flag if flag.starts_with("-l") && flag.len() > 2 => {
                opts.link_libs.push(flag[2..].to_string());
            }
            "-O0" => opts.opt_level = 0,
            "-O1" | "-O2" | "-O3" => opts.opt_level = 1,
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown flag '{}'", flag);
                process::exit(1);
            }
            file => {
                input = Some(PathBuf::from(file));
            }
        }
        i += 1;
    }

    let Some(source_path) = input else {
        eprintln!("Kon .cho file compile korbo? Path dao! (try `cho --help`)");
        process::exit(1);
    };

    match cmd {
        "check" | "dekho" | "দেখো" => cmd_check(&source_path, opts.diag_mode),
        "build" | "banao" | "বানাও" => {
            let out_path = output.unwrap_or_else(|| {
                if opts.emit_obj_only {
                    let stem = source_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("a");
                    PathBuf::from(format!("./{}.o", stem))
                } else {
                    default_output_path(&source_path)
                }
            });
            let started = Instant::now();
            if let Err(err) = compile_file_to_binary(&source_path, &out_path, &opts) {
                eprint!("{}", err);
                if !err.ends_with('\n') {
                    eprintln!();
                }
                process::exit(1);
            }
            let ms = started.elapsed().as_millis();
            match opts.diag_mode {
                DiagMode::Banglish => {
                    let kind = if opts.emit_obj_only { "Object" } else { "Binary" };
                    println!("Compile done! {} ready: {} ({}ms)", kind, out_path.display(), ms);
                }
                DiagMode::Serious => {
                    println!("Compiled {} -> {} ({}ms)", source_path.display(), out_path.display(), ms);
                }
            }
        }
        "run" | "doura" | "দৌড়া" | "দৌড়া" => {
            let tmp_bin = std::env::temp_dir().join(format!(
                "cho_run_{}_{}",
                source_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("app"),
                process::id()
            ));
            if let Err(err) = compile_file_to_binary(&source_path, &tmp_bin, &opts) {
                eprint!("{}", err);
                if !err.ends_with('\n') {
                    eprintln!();
                }
                process::exit(1);
            }
            let status = Command::new(&tmp_bin).status();
            let _ = std::fs::remove_file(&tmp_bin);
            match status {
                Ok(st) => {
                    let code = st.code().unwrap_or(1);
                    process::exit(code);
                }
                Err(e) => {
                    eprintln!("Binary run kora gelo na: {}", e);
                    process::exit(1);
                }
            }
        }
        other => {
            eprintln!("'{}' command ta chini na! Use: doura (run), banao (build), or dekho (check).", other);
            process::exit(1);
        }
    }
}

fn cmd_check(source_path: &Path, mode: DiagMode) {
    let filename = source_path.display().to_string();
    let loaded = match cho::loader::load_program(source_path, mode) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e);
            process::exit(1);
        }
    };
    let source = std::fs::read_to_string(source_path).unwrap_or_default();
    match cho::types::check(&loaded.program) {
        Ok(_) => match mode {
            DiagMode::Banglish => println!("Shob thik ase! Zero error in {}", filename),
            DiagMode::Serious => println!("OK: {}", filename),
        },
        Err(diags) => {
            for d in diags {
                eprint!("{}", d.render(&filename, &source, mode));
            }
            process::exit(1);
        }
    }
}

fn default_output_path(source_path: &Path) -> PathBuf {
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("a.out");
    PathBuf::from(format!("./{}", stem))
}

fn print_help() {
    println!(
        "\
cho-lang 0.1.0 — Banglish native x86-64 compiler

USAGE:
    cho <command> <file.cho> [options]

COMMANDS:
    doura <file.cho>    Compile and execute immediately (alias: run)
    banao <file.cho>    Compile directly to raw x86-64 machine code & native binary (alias: build)
    dekho <file.cho>    Lex, parse, and type-check without emitting a binary (alias: check)

OPTIONS:
    -o, --output <path>        Output binary path (for build)
    --target <macos-x64|linux-x64>  Target platform (default: host)
    --emit-obj                      Emit only the relocatable .o file (skip ld)
    --standalone                    Emit a zero-linker static Linux x86-64 ELF executable
    -l <lib>                        Link against a C library (e.g. -l sqlite3)
    --serious                       Use standard English diagnostics instead of Banglish
    -O0 / -O1                       Optimization level (default: -O1 IR + linear-scan regalloc)
    --dump-ast                      Print parsed AST to stderr
    --dump-ir                       Print Cho IR to stderr
    --dump-hex                      Print raw emitted x86-64 machine code bytes
    --keep-obj                 Keep the generated Mach-O / ELF .o object file
    -h, --help                 Show this help message
    -V, --version              Show version"
    );
}
