#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use cho::{compile_file_to_binary, CompileOptions};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cho_test_{}_{}_{}", name, std::process::id(), id));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

pub fn compile_and_run(name: &str, source: &str, opt_level: u8) -> (i32, String) {
    let dir = temp_dir(&format!("{}_O{}", name, opt_level));
    let src_path = dir.join(format!("{}.cho", name));
    let bin_path = dir.join(name);
    std::fs::write(&src_path, source).expect("write temp source");

    let mut opts = CompileOptions::default();
    opts.opt_level = opt_level;
    compile_file_to_binary(&src_path, &bin_path, &opts)
        .unwrap_or_else(|e| panic!("compilation failed for {} (-O{}):\n{}", name, opt_level, e));

    let out = Command::new(&bin_path)
        .output()
        .unwrap_or_else(|e| panic!("failed to execute {} (-O{}): {}", name, opt_level, e));

    let _ = std::fs::remove_dir_all(&dir);
    let code = out.status.code().expect("process terminated by signal");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    (code, stdout)
}

pub fn run_exit_code(name: &str, source: &str) -> i32 {
    compile_and_run(name, source, 0).0
}

pub fn run_both_opts(name: &str, source: &str) -> (i32, String) {
    let (c0, s0) = compile_and_run(name, source, 0);
    let (c1, s1) = compile_and_run(name, source, 1);
    assert_eq!(
        (c0, &s0),
        (c1, &s1),
        "O0 vs O1 mismatch for '{}':\n  -O0: code={} out={:?}\n  -O1: code={} out={:?}",
        name,
        c0,
        s0,
        c1,
        s1
    );
    (c0, s0)
}

pub fn compile_and_run_stdin(name: &str, source: &str, stdin_bytes: &[u8]) -> (i32, String) {
    let dir = temp_dir(name);
    let src_path = dir.join(format!("{}.cho", name));
    let bin_path = dir.join(name);
    std::fs::write(&src_path, source).expect("write temp source");

    compile_file_to_binary(&src_path, &bin_path, &CompileOptions::default())
        .unwrap_or_else(|e| panic!("compilation failed for {}:\n{}", name, e));

    let mut child = Command::new(&bin_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("failed to spawn {}: {}", name, e));

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin_bytes)
        .expect("write stdin");

    let out = child.wait_with_output().expect("wait child");
    let _ = std::fs::remove_dir_all(&dir);

    let code = out.status.code().expect("process terminated by signal");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    (code, stdout)
}
