mod common;

use std::process::Command;

use cho::codegen::Target;
use cho::{compile_file_to_binary, ir, lexer, opt, parser, types, CompileOptions};
use common::{compile_and_run, run_both_opts, run_exit_code, temp_dir};

#[test]
fn eight_arg_call_system_v_abi() {
    let src = "\
kaj sum8(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64) -> i64 {
    dao a + b + c + d + e + f + g * 2 + h * 3
}

kaj shuru() -> i32 {
    fix inner = sum8(1, 2, 3, 4, 5, 6, 7, 8)
    fix outer = sum8(1, 1, 1, 1, 1, 1, inner - 50, 1)
    dao outer + sum8(1, 2, 3, 4, 5, 6, 7, 8)
}
";
    assert_eq!(run_exit_code("eight_args", src), 86);
}

#[test]
fn internal_calls_7_and_9_args() {
    let src = "\
ano \"io\"

kaj sum7(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64) -> i64 {
    dao a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7
}

kaj sum9(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64) -> i64 {
    dao a + b + c + d + e + f + g * 2 + h * 3 + i * 4
}

kaj shuru() -> i32 {
    fix s7 = sum7(1, 2, 3, 4, 5, 6, 7)
    fix s9 = sum9(1, 2, 3, 4, 5, 6, 7, 8, 9)
    fix nested = sum9(sum7(1,1,1,1,1,1,1), 1, 1, 1, 1, 1, 1, 1, 1)
    dekhao(\"%lld %lld %lld\\n\", s7, s9, nested)
    dao 0
}
";
    let (code, stdout) = run_both_opts("calls_7_9", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "140 95 42\n");
}

#[test]
fn ir_constant_folding_and_dce() {
    let src = "kaj shuru() -> i32 { dao 2 + 3 * 4 }";
    let tokens = lexer::tokenize(src).unwrap();
    let ast = parser::parse(&tokens).unwrap();
    let typed = types::check(&ast).unwrap();
    let mut ir_prog = ir::lower_program(&typed, Target::host());
    opt::optimize_program(&mut ir_prog, 1);
    let dumped = ir_prog.dump();
    assert!(dumped.contains("const 14"), "expected folded const 14 in IR:\n{}", dumped);
    assert!(!dumped.contains("Mul"), "expected Mul folded away in IR:\n{}", dumped);
}

#[test]
fn prime_sieve_matches_o0_and_o1() {
    let src = "\
kaj is_prime(n: i64) -> bool {
    jodi n < 2 { dao mittha }
    dhor d: i64 = 2
    joto d * d <= n {
        jodi n % d == 0 { dao mittha }
        d += 1
    }
    dao sotto
}

kaj shuru() -> i32 {
    dhor count: i64 = 0
    dhor n: i64 = 2
    joto n <= 2000 {
        jodi is_prime(n) {
            count += 1
        }
        n += 1
    }
    dao count
}
";
    let (c0, _) = compile_and_run("primes", src, 0);
    let (c1, _) = compile_and_run("primes", src, 1);
    assert_eq!(c0, 303 % 256);
    assert_eq!(c1, 303 % 256);
}

#[test]
fn heavy_register_pressure_spilling_across_calls() {
    let src = "\
kaj id(x: i64) -> i64 { dao x }

kaj shuru() -> i32 {
    fix a1 = id(1)
    fix a2 = id(2)
    fix a3 = id(3)
    fix a4 = id(4)
    fix a5 = id(5)
    fix a6 = id(6)
    fix a7 = id(7)
    fix a8 = id(8)
    fix a9 = id(9)
    fix a10 = id(10)
    fix a11 = id(11)
    fix a12 = id(12)
    dao a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12
}
";
    let (c1, _) = compile_and_run("spill", src, 1);
    assert_eq!(c1, 78);
}

#[test]
fn cross_emit_linux_elf64_validates_with_objdump() {
    let src = "\
baire kaj printf(fmt: *u8, ...) -> i32

kaj helper(n: i64) -> i64 {
    dao n * 2
}

kaj shuru() -> i32 {
    printf(\"VPS ready: %lld\\n\", helper(21))
    dao 0
}
";
    let dir = temp_dir("elf64_basic");
    let src_path = dir.join("vps.cho");
    let obj_path = dir.join("vps.o");
    std::fs::write(&src_path, src).unwrap();

    let mut opts = CompileOptions::default();
    opts.target = Target::LinuxX64;
    opts.emit_obj_only = true;
    compile_file_to_binary(&src_path, &obj_path, &opts).unwrap();

    let out = Command::new("/usr/bin/objdump")
        .args(["-h", "-t", "-r", "-d"])
        .arg(&obj_path)
        .output()
        .expect("run objdump");

    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        out.status.success(),
        "objdump rejected ELF64 object:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(".text"), "missing .text");
    assert!(text.contains(".rodata"), "missing .rodata");
    assert!(text.contains(".rela.text"), "missing .rela.text");
    assert!(text.contains("R_X86_64_PC32"), "missing R_X86_64_PC32");
    assert!(text.contains("R_X86_64_PLT32"), "missing R_X86_64_PLT32");
    assert!(text.contains("main"), "missing main symbol");
    assert!(text.contains("printf"), "missing printf symbol");
}

#[test]
fn cross_emit_http_linux_elf64() {
    let dir = temp_dir("elf64_http");
    let src_path = dir.join("http_api.cho");
    let obj_path = dir.join("http_api.o");
    let src = "\
ano \"net\"
ano \"http\"
ano \"mem\"

kaj shuru() {
    srv = tcp_listen(8080)
    shesh tcp_close(srv)
    c = tcp_accept(srv)
    shesh tcp_close(c)
    a = arena_banao(4096)
    shesh arena_faka(&a)
    http_send_json(c, &a, 200, \"{\\\"ok\\\":true}\")
}
";
    std::fs::write(&src_path, src).unwrap();

    let mut opts = CompileOptions::default();
    opts.target = Target::LinuxX64;
    opts.emit_obj_only = true;
    compile_file_to_binary(&src_path, &obj_path, &opts)
        .expect("cross-emit http_api.cho to ELF64");

    let out = Command::new("/usr/bin/objdump")
        .args(["-h", "-r"])
        .arg(&obj_path)
        .output()
        .expect("run objdump");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(".text"));
    assert!(text.contains(".rodata"));
    assert!(text.contains("socket"));
    assert!(text.contains("bind"));
    assert!(text.contains("listen"));
}

#[test]
fn standalone_linux_elf64_static_executable() {
    let src = "\
kaj helper(a: i64, b: i64) -> i64 {
    dao a + b
}

kaj shuru() -> i32 {
    dao helper(40, 2)
}
";
    let dir = temp_dir("elf64_static");
    let src_path = dir.join("static.cho");
    let bin_path = dir.join("static_linux");
    std::fs::write(&src_path, src).unwrap();

    let mut opts = CompileOptions::default();
    opts.target = Target::LinuxX64;
    opts.standalone = true;
    compile_file_to_binary(&src_path, &bin_path, &opts)
        .expect("emit standalone Linux ELF64");

    let file_out = Command::new("/usr/bin/file").arg(&bin_path).output().unwrap();
    let file_txt = String::from_utf8_lossy(&file_out.stdout);
    assert!(
        file_txt.contains("ELF 64-bit LSB executable") && file_txt.contains("x86-64"),
        "unexpected file output: {}",
        file_txt
    );

    let obj_out = Command::new("/usr/bin/objdump")
        .args(["-p"])
        .arg(&bin_path)
        .output()
        .unwrap();
    let elf_bytes = std::fs::read(&bin_path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(obj_out.status.success());
    let obj_txt = String::from_utf8_lossy(&obj_out.stdout);
    assert!(obj_txt.contains("LOAD"), "missing PT_LOAD program header");

    let stub = &elf_bytes[0x1000..0x1011];
    assert_eq!(stub[0], 0xE8, "expected call main opcode");
    assert_eq!(&stub[5..8], &[0x48, 0x89, 0xC7], "expected mov rdi, rax");
    assert_eq!(
        &stub[8..15],
        &[0x48, 0xC7, 0xC0, 60, 0, 0, 0],
        "expected mov rax, 60"
    );
    assert_eq!(&stub[15..17], &[0x0F, 0x05], "expected syscall");
}
