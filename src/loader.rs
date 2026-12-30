//! Multi-file module loader for bare bundles (`ano "io"`, `ano "sqlite"`),
//! `ano "std/..."`, and relative `.cho` imports.
//! Also collects `joro "<lib>"` directives so bundles auto-link C libraries!

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::ast::{Item, Program};
use crate::diag::DiagMode;
use crate::lexer::tokenize;
use crate::parser::parse;

pub struct LoadedProgram {
    pub program: Program,
    pub link_libs: Vec<String>,
}

pub fn load_program(entry_path: &Path, diag_mode: DiagMode) -> Result<LoadedProgram, String> {
    let mut visited = HashSet::new();
    let mut items = Vec::new();
    let mut link_libs = Vec::new();
    let mut seen_libs = HashSet::new();
    let mut seen_externs = HashSet::new();
    let mut seen_structs = HashSet::new();
    let mut seen_enums = HashSet::new();

    load_recursive(
        entry_path,
        entry_path,
        diag_mode,
        &mut visited,
        &mut items,
        &mut link_libs,
        &mut seen_libs,
        &mut seen_externs,
        &mut seen_structs,
        &mut seen_enums,
    )?;

    Ok(LoadedProgram {
        program: Program { items },
        link_libs,
    })
}

#[allow(clippy::too_many_arguments)]
fn load_recursive(
    file_path: &Path,
    entry_path: &Path,
    diag_mode: DiagMode,
    visited: &mut HashSet<PathBuf>,
    out_items: &mut Vec<Item>,
    out_libs: &mut Vec<String>,
    seen_libs: &mut HashSet<String>,
    seen_externs: &mut HashSet<String>,
    seen_structs: &mut HashSet<String>,
    seen_enums: &mut HashSet<String>,
) -> Result<(), String> {
    let canonical = std::fs::canonicalize(file_path).map_err(|e| {
        format!(
            "'{}' file ta khuje pai nai: {}",
            file_path.display(),
            e
        )
    })?;
    if !visited.insert(canonical.clone()) {
        return Ok(());
    }

    let source = std::fs::read_to_string(&canonical).map_err(|e| {
        format!(
            "'{}' file ta pora gelo na: {}",
            canonical.display(),
            e
        )
    })?;
    let filename = canonical.display().to_string();

    let tokens = tokenize(&source).map_err(|diags| {
        diags
            .iter()
            .map(|d| d.render(&filename, &source, diag_mode))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let prog = parse(&tokens).map_err(|diags| {
        diags
            .iter()
            .map(|d| d.render(&filename, &source, diag_mode))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    let parent_dir = canonical.parent().unwrap_or_else(|| Path::new("."));

    // First load imports (depth-first)
    for item in &prog.items {
        if let Item::Import { path, .. } = item {
            let target = resolve_import_path(path, parent_dir, entry_path)?;
            load_recursive(
                &target,
                entry_path,
                diag_mode,
                visited,
                out_items,
                out_libs,
                seen_libs,
                seen_externs,
                seen_structs,
                seen_enums,
            )?;
        }
    }

    // Then append this module's items and auto-link directives
    for item in prog.items {
        match item {
            Item::Import { .. } => {}
            Item::Link { lib, .. } => {
                if seen_libs.insert(lib.clone()) {
                    out_libs.push(lib);
                }
            }
            Item::ExternFunction(ext) => {
                if seen_externs.insert(ext.name.clone()) {
                    out_items.push(Item::ExternFunction(ext));
                }
            }
            Item::Struct(st) => {
                if seen_structs.insert(st.name.clone()) {
                    out_items.push(Item::Struct(st));
                }
            }
            Item::Enum(en) => {
                if seen_enums.insert(en.name.clone()) {
                    out_items.push(Item::Enum(en));
                }
            }
            Item::Function(f) => out_items.push(Item::Function(f)),
        }
    }

    Ok(())
}

fn push_std_candidates(candidates: &mut Vec<PathBuf>, rel_with_std: &str, entry_path: &Path) {
    let trimmed = rel_with_std.trim_start_matches("std/");
    if let Ok(std_dir) = std::env::var("CHO_STD_DIR") {
        candidates.push(PathBuf::from(std_dir).join(trimmed));
    }
    if let Some(entry_dir) = entry_path.parent() {
        candidates.push(entry_dir.join(rel_with_std));
        if let Some(up) = entry_dir.parent() {
            candidates.push(up.join(rel_with_std));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(rel_with_std));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            candidates.push(dir.join(rel_with_std));
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel_with_std));
}

fn resolve_import_path(import_str: &str, from_dir: &Path, entry_path: &Path) -> Result<PathBuf, String> {
    let with_ext = if import_str.ends_with(".cho") {
        import_str.to_string()
    } else {
        format!("{}.cho", import_str)
    };

    let mut candidates = Vec::new();

    // 1. Relative to the importing file
    candidates.push(from_dir.join(&with_ext));

    // 2. Explicit `std/...` path
    if with_ext.starts_with("std/") {
        push_std_candidates(&mut candidates, &with_ext, entry_path);
    } else if !with_ext.contains('/') && !with_ext.contains('\\') {
        // 3. Bare bundle name like `ano "io"` or `ano "sqlite"` -> resolve in `std/`
        let std_rel = format!("std/{}", with_ext);
        push_std_candidates(&mut candidates, &std_rel, entry_path);
    }

    for cand in &candidates {
        if cand.is_file() {
            return Ok(cand.clone());
        }
    }

    Err(format!(
        "'{}' module ta khuje pai nai! (imported from '{}')",
        import_str,
        from_dir.display()
    ))
}
