//! cho-lang compiler library.

pub mod ast;
pub mod codegen;
pub mod diag;
pub mod ir;
pub mod lexer;
pub mod linker;
pub mod loader;
pub mod opt;
pub mod parser;
pub mod types;

use std::path::Path;

use crate::codegen::{elf, elf_exec, ir_emit, macho, x86_64, CompiledModule, Target};
use crate::diag::{DiagMode, Diagnostic};

#[derive(Debug, Clone)]
pub struct CompileOptions {
    pub target: Target,
    pub diag_mode: DiagMode,
    pub dump_ast: bool,
    pub dump_ir: bool,
    pub dump_hex: bool,
    pub keep_obj: bool,
    pub emit_obj_only: bool,
    pub standalone: bool,
    pub link_libs: Vec<String>,
    pub opt_level: u8,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            target: Target::host(),
            diag_mode: DiagMode::Banglish,
            dump_ast: false,
            dump_ir: false,
            dump_hex: false,
            keep_obj: false,
            emit_obj_only: false,
            standalone: false,
            link_libs: Vec::new(),
            opt_level: 1,
        }
    }
}

pub fn check_source(source: &str) -> Result<types::TypedProgram, Vec<Diagnostic>> {
    let tokens = lexer::tokenize(source)?;
    let ast = parser::parse(&tokens)?;
    types::check(&ast)
}

pub fn compile_typed_to_module(typed: &types::TypedProgram, opts: &CompileOptions) -> CompiledModule {
    let module = if opts.opt_level >= 1 || opts.dump_ir {
        let mut ir_prog = ir::lower_program(typed, opts.target);
        opt::optimize_program(&mut ir_prog, opts.opt_level);
        if opts.dump_ir {
            eprintln!("=== CHO IR (-O{}) ===\n{}", opts.opt_level, ir_prog.dump());
        }
        if opts.opt_level >= 1 {
            ir_emit::emit_ir_program(&ir_prog, opts.target)
        } else {
            codegen::compile_program(typed, opts.target)
        }
    } else {
        codegen::compile_program(typed, opts.target)
    };

    if opts.dump_hex {
        eprintln!(
            "=== RAW x86-64 MACHINE CODE ({} bytes) ===\n{}",
            module.code.len(),
            x86_64::format_hex_dump(&module.code)
        );
    }

    module
}

pub fn compile_source_to_module(
    source: &str,
    opts: &CompileOptions,
) -> Result<CompiledModule, Vec<Diagnostic>> {
    let tokens = lexer::tokenize(source)?;
    let ast = parser::parse(&tokens)?;
    if opts.dump_ast {
        eprintln!("=== AST ===\n{:#?}\n", ast);
    }
    let typed = types::check(&ast)?;
    Ok(compile_typed_to_module(&typed, opts))
}

pub fn compile_file_to_binary(
    source_path: &Path,
    out_path: &Path,
    opts: &CompileOptions,
) -> Result<(), String> {
    let loaded = loader::load_program(source_path, opts.diag_mode)?;
    let ast = loaded.program;
    if opts.dump_ast {
        eprintln!("=== AST ===\n{:#?}\n", ast);
    }

    let source = std::fs::read_to_string(source_path).unwrap_or_default();
    let filename = source_path.display().to_string();
    let typed = types::check(&ast).map_err(|diags| {
        diags
            .iter()
            .map(|d| d.render(&filename, &source, opts.diag_mode))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    let module = compile_typed_to_module(&typed, opts);

    if opts.standalone {
        if opts.target != Target::LinuxX64 {
            return Err(
                "--standalone ekhon Linux x86-64 ELF er jonno available (--target linux-x64 --standalone)!"
                    .to_string(),
            );
        }
        let elf_bytes = elf_exec::write_standalone_elf_exec(&module)?;
        std::fs::write(out_path, &elf_bytes)
            .map_err(|e| format!("failed to write standalone ELF '{}': {}", out_path.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(out_path, std::fs::Permissions::from_mode(0o755));
        }
        return Ok(());
    }

    let obj_bytes = match opts.target {
        Target::MacosX64 => macho::write_macho_object(&module),
        Target::LinuxX64 => elf::write_elf_object(&module),
    };

    if opts.emit_obj_only {
        std::fs::write(out_path, &obj_bytes)
            .map_err(|e| format!("failed to write object file '{}': {}", out_path.display(), e))?;
        return Ok(());
    }

    let obj_path = out_path.with_extension("o");
    std::fs::write(&obj_path, &obj_bytes)
        .map_err(|e| format!("failed to write object file '{}': {}", obj_path.display(), e))?;

    let mut all_libs = loaded.link_libs;
    for lib in &opts.link_libs {
        if !all_libs.contains(lib) {
            all_libs.push(lib.clone());
        }
    }

    let link_result = linker::link_object(&obj_path, out_path, opts.target, &all_libs);

    if !opts.keep_obj {
        let _ = std::fs::remove_file(&obj_path);
    }

    link_result
}
