use cho::check_source;
use cho::diag::DiagMode;

#[test]
fn syntax_and_core_diagnostics() {
    let err_brace = check_source("kaj shuru() -> i32 { dao 0").unwrap_err();
    let bn = err_brace[0].render("test.cho", "kaj shuru() -> i32 { dao 0", DiagMode::Banglish);
    let en = err_brace[0].render("test.cho", "kaj shuru() -> i32 { dao 0", DiagMode::Serious);
    assert!(bn.contains("Block er sheshe '}' lagbe"));
    assert!(en.contains("expected '}'"));

    let err_div = check_source("kaj shuru() -> i32 { dao 10 / 0 }").unwrap_err();
    assert_eq!(err_div[0].code, "E0308");
    assert!(err_div[0].message(DiagMode::Banglish).contains("Zero (0)"));
    assert!(err_div[0].message(DiagMode::Serious).contains("division or modulo by zero"));

    let err_ty = check_source("kaj shuru() -> i32 { dao sotto }").unwrap_err();
    assert_eq!(err_ty[0].code, "E0304");
    assert!(err_ty[0].message(DiagMode::Banglish).contains("i32"));
    assert!(err_ty[0].message(DiagMode::Serious).contains("mismatched return type"));

    let err_main = check_source("kaj onno() -> i32 { dao 1 }").unwrap_err();
    assert_eq!(err_main[0].code, "E0205");
    assert!(err_main[0].message(DiagMode::Banglish).contains("shuru"));
    assert!(err_main[0].message(DiagMode::Serious).contains("missing entry point"));
}

#[test]
fn scoping_and_control_flow_diagnostics() {
    let cases = [
        ("E0201", "kaj shuru() -> i32 { dao unknown_var }", "Chini na", "undefined variable"),
        ("E0202", "kaj shuru() -> i32 { fix x = 1\nx = 2\ndao x }", "fix", "immutable"),
        ("E0203", "kaj shuru() -> i32 { tham\ndao 0 }", "Loop er baire", "outside of a loop"),
        ("E0204", "kaj shuru() -> i32 { dao missing_fn() }", "Khuje pai nai", "undefined function"),
        ("E0311", "kaj f(a: i64) -> i64 { dao a }\nkaj shuru() -> i32 { dao f(1, 2) }", "argument", "expects 1"),
        ("E0312", "kaj f(a: i64) -> i64 { dao a }\nkaj shuru() -> i32 { dao f(sotto) }", "i64", "expects 'i64'"),
        ("E0313", "kaj shuru() -> i32 { jodi 42 { dao 1 }\ndao 0 }", "bool", "must be 'bool'"),
    ];

    for (code, src, bn_sub, en_sub) in cases {
        let errs = check_source(src).unwrap_err();
        assert_eq!(errs[0].code, code, "wrong code for {}", src);
        assert!(
            errs[0].message(DiagMode::Banglish).contains(bn_sub),
            "Banglish mismatch for {}: {}",
            code,
            errs[0].message(DiagMode::Banglish)
        );
        assert!(
            errs[0].message(DiagMode::Serious).contains(en_sub),
            "Serious mismatch for {}: {}",
            code,
            errs[0].message(DiagMode::Serious)
        );
    }
}

#[test]
fn pointer_and_cast_diagnostics() {
    let e_addr = check_source("kaj shuru() -> i32 { fix p = &42\ndao 0 }").unwrap_err();
    assert_eq!(e_addr[0].code, "E0314");
    assert!(e_addr[0].message(DiagMode::Banglish).contains("variable"));

    let e_deref = check_source("kaj shuru() -> i32 { dhor x = 5\ndao *x }").unwrap_err();
    assert_eq!(e_deref[0].code, "E0315");
    assert!(e_deref[0].message(DiagMode::Serious).contains("non-pointer"));

    let e_cast = check_source("kaj noop() -> nai {}\nkaj shuru() -> i32 { dao noop() as i32 }").unwrap_err();
    assert_eq!(e_cast[0].code, "E0316");
}

#[test]
fn no_panic_on_malformed_inputs() {
    let bad_inputs = [
        "kaj shuru() -> i32 { dao \"unterminated",
        "/* unclosed comment kaj shuru() -> i32 { dao 0 }",
        "kaj shuru() -> i32 { dao 0",
        "kaj foo() -> i32 { dao 1 }",
        "kaj shuru() -> i32 { dao 99999999999999999999999999 }",
        "kaj shuru() -> i32 { dao \"bad\\q\" }",
        "rup A { x: i64 }\nrup A { y: i64 }\nkaj shuru() -> i32 { dao 0 }",
        "rup A { x: i64 }\nkaj shuru() -> i32 { dhor a = A { x: 1 }\ndao a.nope }",
        "kaj shuru() -> i32 { dhor x = 1\ndao *x }",
        "kaj shuru() -> i32 { tham\ndao 0 }",
        "kaj v() -> nai {}\nkaj shuru() -> i32 { dao v() as i32 }",
        "kaj f(a: i64) -> i64 { dao a }\nkaj shuru() -> i32 { dao f(1, 2) }",
        "kaj shuru() -> i32 { fix x = 1\nx = 2\ndao x }",
        "kaj shuru() -> i32 { dao 10 / 0 }",
        "joro 123\nkaj shuru() -> i32 { dao 0 }",
    ];

    for (i, src) in bad_inputs.iter().enumerate() {
        let res = check_source(src);
        assert!(
            res.is_err(),
            "malformed input #{} unexpectedly succeeded: {:?}",
            i,
            src
        );
    }
}
