mod common;

use common::{compile_and_run, run_both_opts, run_exit_code};

#[test]
fn constant_return_42() {
    let code = run_exit_code("const42", "kaj shuru() -> i32 { dao 42 }");
    assert_eq!(code, 42);
}

#[test]
fn arithmetic_precedence() {
    assert_eq!(
        run_exit_code("prec1", "kaj shuru() -> i32 { dao (10 + 11) * 2 }"),
        42
    );
    assert_eq!(
        run_exit_code("prec2", "kaj shuru() -> i32 { dao 2 + 3 * 4 }"),
        14
    );
}

#[test]
fn div_mod_sub() {
    let src = "kaj shuru() -> i32 { dao 100 / 3 - 30 + (17 % 5) }";
    assert_eq!(run_exit_code("divmodsub", src), 5);
}

#[test]
fn unary_negation() {
    let src = "kaj shuru() -> i32 { dao -(-15) + 5 }";
    assert_eq!(run_exit_code("unary_neg", src), 20);
}

#[test]
fn optional_newlines_multiline_expr() {
    let src = "\
kaj shuru() -> i32 {
    dao 20 +
    15 +
    7
}
";
    assert_eq!(run_exit_code("multiline", src), 42);
}

#[test]
fn variables_mutation_and_shadowing() {
    let src = "\
kaj shuru() -> i32 {
    fix base: i64 = 10
    dhor x = base
    x += 5
    x *= 2
    x -= 4
    x /= 2
    {
        dhor x = 100
        x += 1
    }
    dao x
}
";
    assert_eq!(run_exit_code("vars_shadow", src), 13);
}

#[test]
fn if_else_if_else_inline_and_multiline() {
    let src = "\
kaj classify(n: i64) -> i64 {
    jodi n < 0 {
        dao 1
    } na jodi n == 0 {
        dao 2
    }
    na {
        dao 3
    }
}

kaj shuru() -> i32 {
    dao classify(-5) * 100 + classify(0) * 10 + classify(9)
}
";
    assert_eq!(run_exit_code("ifelse", src), 123);
}

#[test]
fn while_loop_sum_1_to_10() {
    let src = "\
kaj shuru() -> i32 {
    dhor i = 1
    dhor sum = 0
    joto i <= 10 {
        sum += i
        i += 1
    }
    dao sum
}
";
    assert_eq!(run_exit_code("while_sum", src), 55);
}

#[test]
fn loop_break_continue_odd_sum() {
    let src = "\
kaj shuru() -> i32 {
    dhor i = 0
    dhor sum = 0
    ghur {
        i += 1
        jodi i > 20 {
            tham
        }
        jodi i % 2 == 0 {
            cholo
        }
        sum += i
    }
    dao sum
}
";
    assert_eq!(run_exit_code("loop_bc", src), 100);
}

#[test]
fn short_circuit_and_or() {
    let src = "\
kaj shuru() -> i32 {
    dhor z = 0
    dhor ans = 0
    jodi z != 0 && (10 / z) == 1 {
        ans += 1
    }
    jodi z == 0 || (10 / z) == 1 {
        ans += 42
    }
    dao ans
}
";
    assert_eq!(run_exit_code("short_circuit", src), 42);
}

#[test]
fn forward_and_nested_function_calls() {
    let src = "\
kaj shuru() -> i32 {
    dao add(mul(3, 4), add(10, 20))
}

kaj add(a: i64, b: i64) -> i64 {
    dao a + b
}

kaj mul(a: i64, b: i64) -> i64 {
    dao a * b
}
";
    assert_eq!(run_exit_code("fwd_calls", src), 42);
}

#[test]
fn recursive_fibonacci() {
    let src = "\
kaj fib(n: i64) -> i64 {
    jodi n <= 1 {
        dao n
    }
    dao fib(n - 1) + fib(n - 2)
}

kaj shuru() -> i32 {
    jodi fib(10) == 55 && fib(12) == 144 {
        dao 55
    }
    dao 1
}
";
    assert_eq!(run_exit_code("fib", src), 55);
}

#[test]
fn bitwise_ops() {
    let src = "\
kaj shuru() -> i32 {
    fix a: i64 = (1 << 5) | (1 << 3) | (1 << 1)
    fix b: i64 = a & 63
    fix c: i64 = (b ^ 10) ^ 10
    fix d: i64 = (c << 2) >> 2
    fix e: i64 = (~0) & 42
    jodi d == 42 && e == 42 {
        dao d
    }
    dao 1
}
";
    assert_eq!(run_exit_code("bitwise", src), 42);
}

#[test]
fn zero_init_scalars() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    dhor a: i64
    dhor b: i32
    dhor c: u8
    dhor f: bool
    dhor p: *u8
    jodi a == 0 && b == 0 && (c as i64) == 0 && !f && p == nai {
        dekhao(\"ZERO_OK\")
        dao 0
    }
    dao 1
}
";
    let (code, stdout) = run_both_opts("zero_scalars", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "ZERO_OK\n");
}

#[test]
fn math_64bit_neg_div_and_shifts() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    fix big: i64 = 10000000000
    fix big2: i64 = big * 3 + 42
    fix q: i64 = -17 / 5
    fix r: i64 = -17 % 5
    fix neg: i64 = -16
    fix sra: i64 = neg >> 2
    fix u: u64 = 18446744073709551615 as u64
    fix srl: u64 = u >> 60
    dekhao(\"%lld %lld %lld %lld %llu\\n\", big2, q, r, sra, srl)
    dao 0
}
";
    let (code, stdout) = run_both_opts("math64", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "30000000042 -3 -2 -4 15\n");
}

#[test]
fn clean_syntax_auto_types_and_js_concat() {
    let src = "\
kaj jog(a, b) {
    dao a + b
}

kaj shuru() {
    nam = \"Ratul\"
    boyosh = 22
    ok = sotto
    dekhao(\"Salam \" + nam + \"! age=\" + boyosh + \" ok=\" + ok)
    dekhao(jog(10, 32))
    dekhao(jog(\"Bangla\", \"desh\"))
    jodi nam == \"Ratul\" && nam != \"Other\" {
        dekhao(\"EQ_OK\")
    } na {
        dekhao(\"EQ_BAD\")
    }
    dhor s = 0
    dhor i = 0
    ghur {
        i += 1
        jodi i == 3 { cholo }
        jodi i > 5 { tham }
        s += i
    }
    dekhao(s)
}
";
    let (code, stdout) = run_both_opts("clean_syntax", src);
    assert_eq!(code, 0);
    assert_eq!(
        stdout,
        "Salam Ratul! age=22 ok=sotto\n42\nBangladesh\nEQ_OK\n12\n"
    );
}

#[test]
fn bangla_unicode_full() {
    let src = "\
আনো \"io\"

গঠন বিন্দু {
    ক: i64,
    খ: i64,
}

কাজ যোগ(a: i64, b: i64) -> i64 {
    ফেরত a + b
}

কাজ গুণ(a: i64, b: i64) -> i64 {
    ফেরত a * b
}

কাজ দূরত্ব_স্কয়ার(p: বিন্দু) -> i64 {
    ফেরত যোগ(গুণ(p.ক, p.ক), গুণ(p.খ, p.খ))
}

কাজ শুরু() -> i32 {
    স্থির p = বিন্দু { ক: ৩, খ: ৪ }
    স্থির d2 = দূরত্ব_স্কয়ার(p)
    দেখাও(\"বিন্দু=(%lld,%lld) দূরত্ব^২=%lld\\n\", p.ক, p.খ, d2)

    ধরো মোট: i64 = ০
    ধরো i: i64 = ১
    যতক্ষণ i <= ১০ {
        মোট += i
        i += ১
    }
    দেখাও(\"১..১০ যোগফল=%lld\\n\", মোট)
    ফেরত ০
}
";
    let (code, stdout) = run_both_opts("bangla_calc", src);
    assert_eq!(code, 0);
    assert!(stdout.contains("25") && stdout.contains("55"), "stdout: {}", stdout);
}

#[test]
fn bangla_unicode_keywords_and_digits() {
    let src = "\
বাইরে \"printf\" কাজ দেখাও_এখন(fmt: *u8, ...) -> i32

কাজ শুরু() -> i32 {
    স্থির ক = ৪০
    স্থির খ = ২
    যদি ক + খ == ৪২ {
        দেখাও_এখন(\"সালাম দুনিয়া! ৪০ + ২ = %lld\\n\", ক + খ)
    }
    ফেরত ক + খ
}
";
    let (code, stdout) = compile_and_run("bangla_hello", src, 0);
    assert_eq!(code, 42);
    assert!(stdout.contains("42") || stdout.contains("৪২"), "stdout: {}", stdout);
}
