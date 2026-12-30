mod common;

use common::{compile_and_run, run_both_opts, run_exit_code};

#[test]
fn pointers_addr_deref_and_swap() {
    let src = "\
kaj swap(a: *i64, b: *i64) -> nai {
    fix tmp = *a
    *a = *b
    *b = tmp
}

kaj shuru() -> i32 {
    dhor x: i64 = 12
    dhor y: i64 = 42
    dhor p = &x
    *p = 99
    swap(&x, &y)
    jodi x == 42 && y == 99 {
        dao 42
    }
    dao 1
}
";
    assert_eq!(run_exit_code("ptr_swap", src), 42);
}

#[test]
fn heap_malloc_indexing_ptr_arithmetic_and_null() {
    let src = "\
baire kaj malloc(size: usize) -> *u8
baire kaj free(ptr: *u8) -> nai

kaj shuru() -> i32 {
    fix raw = malloc(32)
    jodi raw == nai {
        dao 99
    }
    fix arr = raw as *i32
    arr[0] = 10
    arr[1] = 20
    arr[2] = 30
    arr[3] = 40
    fix third = *(arr + 2)
    fix sum = arr[0] + arr[1] + third + arr[3]

    raw[0] = 77 as u8
    raw[1] = 88 as u8
    fix bsum = (raw[0] as i64) + (raw[1] as i64)

    free(raw)
    jodi sum == 100 && bsum == 165 {
        dao 0
    }
    dao 1
}
";
    assert_eq!(run_exit_code("heap_idx", src), 0);
}

#[test]
fn integer_casts_sign_and_zero_extension() {
    let src = "\
kaj shuru() -> i32 {
    fix neg: i64 = -1
    fix as_u8 = neg as u8
    fix as_i8 = neg as i8
    fix as_i32 = neg as i32
    jodi (as_u8 as i64) == 255 && (as_i8 as i64) == -1 && (as_i32 as i64) == -1 {
        dao 42
    }
    dao 1
}
";
    assert_eq!(run_exit_code("casts", src), 42);
}

#[test]
fn structs_nested_autoderf_return_and_sizeof() {
    let src = "\
rup Point {
    x: i32,
    y: i64,
}

rup Rect {
    origin: Point,
    w: i64,
}

kaj make_point(x: i32, y: i64) -> Point {
    dao Point { x: x, y: y }
}

kaj shuru() -> i32 {
    dhor p = make_point(10, 32)
    fix pp = &p
    pp.x += 5

    dhor r = Rect {
        origin: Point { x: p.x, y: p.y },
        w: 100,
    }
    fix sz = sizeof(Point)
    dao (r.origin.x as i64) + r.origin.y + (sz as i64) - 21
}
";
    assert_eq!(run_exit_code("structs_full", src), 42);
}

#[test]
fn enums_default_and_explicit_values() {
    let src = "\
jat HttpStatus {
    Ok = 200,
    Created,
    NotFound = 404,
}

kaj shuru() -> i32 {
    fix s = HttpStatus.Created
    jodi (s as i64) == 201 && (HttpStatus.NotFound as i64) == 404 {
        dao 42
    }
    dao 1
}
";
    assert_eq!(run_exit_code("enums", src), 42);
}

#[test]
fn fixed_arrays_zero_init_and_decay() {
    let src = "\
kaj shuru() -> i32 {
    dhor buf: [u8; 64]
    buf[0] = 65 as u8
    buf[1] = 66 as u8
    fix p = buf as *u8
    jodi (buf[63] as i64) == 0 && (p[0] as i64) == 65 && (p[1] as i64) == 66 {
        dao 42
    }
    dao 1
}
";
    assert_eq!(run_exit_code("arrays", src), 42);
}

#[test]
fn defer_lifo_early_return_and_loop_break() {
    let src = "\
baire kaj printf(fmt: *u8, ...) -> i32

kaj early(flag: bool) -> i64 {
    dhor x: i64 = 10
    shesh printf(\"1\")
    shesh {
        printf(\"2\")
    }
    jodi flag {
        dao x
    }
    x = 20
    dao x
}

kaj loop_test() -> nai {
    dhor i = 0
    joto i < 3 {
        shesh printf(\"L%lld\", i)
        jodi i == 1 {
            tham
        }
        i += 1
    }
}

kaj shuru() -> i32 {
    fix r = early(sotto)
    printf(\"=%lld|\", r)
    loop_test()
    dao 0
}
";
    let (code, stdout) = compile_and_run("defer_all", src, 0);
    assert_eq!(code, 0);
    assert_eq!(stdout, "21=10|L1L1");
}

#[test]
fn inline_arena_allocator() {
    let src = "\
baire kaj malloc(size: usize) -> *u8
baire kaj free(ptr: *u8) -> nai

rup Arena {
    base: *u8,
    cap: usize,
    used: usize,
}

kaj arena_banao(cap: usize) -> Arena {
    dao Arena { base: malloc(cap), cap: cap, used: 0 }
}

kaj arena_alloc(a: *Arena, size: usize) -> *u8 {
    fix aligned = (size + 7) & (~7)
    jodi a.used + aligned > a.cap {
        dao nai
    }
    fix p = a.base + a.used
    a.used += aligned
    dao p
}

kaj arena_faka(a: *Arena) -> nai {
    free(a.base)
    a.base = nai
}

kaj shuru() -> i32 {
    dhor arena = arena_banao(1024)
    shesh arena_faka(&arena)

    fix p1 = arena_alloc(&arena, 5) as *i32
    fix p2 = arena_alloc(&arena, 8) as *i32
    *p1 = 20
    *p2 = 22
    jodi arena.used == 16 && (*p1 + *p2) == 42 {
        dao 42
    }
    dao 1
}
";
    assert_eq!(run_exit_code("arena", src), 42);
}

#[test]
fn struct_by_value_and_return() {
    let src = "\
ano \"io\"

rup Rect {
    x: i32,
    y: i32,
    w: i64,
    h: i64,
}

kaj make_rect(x: i32, y: i32, w: i64, h: i64) -> Rect {
    dao Rect { x: x, y: y, w: w, h: h }
}

kaj area(r: Rect) -> i64 {
    dao r.w * r.h + (r.x as i64) + (r.y as i64)
}

kaj scale_rect(r: Rect, k: i64) -> Rect {
    dao Rect { x: r.x, y: r.y, w: r.w * k, h: r.h * k }
}

kaj shuru() -> i32 {
    fix r1 = make_rect(3, 4, 10, 20)
    fix r2 = scale_rect(r1, 2)
    dekhao(\"%lld %lld %lld\\n\", area(r1), area(r2), area(make_rect(1, 2, 5, 6)))
    dao 0
}
";
    let (code, stdout) = run_both_opts("struct_byval", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "207 807 33\n");
}

#[test]
fn defer_preserves_return_value() {
    let src = "\
ano \"io\"

kaj f() -> i64 {
    dhor x: i64 = 10
    shesh {
        x = 99
        printf(\"D1\")
    }
    shesh printf(\"D2\")
    dao x
}

kaj shuru() -> i32 {
    fix v = f()
    dekhao(\"=%lld\\n\", v)
    dao 0
}
";
    let (code, stdout) = run_both_opts("defer_ret", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "D2D1=10\n");
}

#[test]
fn first_class_arrays_1d_2d_repeat_len() {
    let src = "
rup Bindu {
    x: i64,
    y: i64,
}

kaj jog_2d(m, r, c) {
    s = 0
    i = 0
    joto i < r {
        j = 0
        joto j < c {
            s += m[i][j]
            j += 1
        }
        i += 1
    }
    dao s
}

kaj shuru() {
    nums = [10, 20, 30, 40]
    sum1 = 0
    i = 0
    joto i < nums.len {
        sum1 += nums[i]
        i += 1
    }

    zeros = [0; 5]
    neg = [-1; 10]
    grid_z = [[0; 3]; 3]
    grid_7 = [[7; 3]; 3]

    grid_z[1][2] = 42
    neg_sum = 0
    i = 0
    joto i < neg.len {
        neg_sum += neg[i]
        i += 1
    }

    names = [\"Dhaka\", \"Sylhet\", \"Khulna\"]
    pts = [
        Bindu { x: 1, y: 2 },
        Bindu { x: 3, y: 4 },
        Bindu { x: 5, y: 6 },
    ]

    mat = [
        [1, 2, 3],
        [4, 5, 6],
    ]

    dekhao(sum1 + \"|\" + nums.len + \"|\" + zeros[4] + \"|\" + neg_sum)
    dekhao(grid_z[1][2] + \"|\" + jog_2d(grid_7, 3, 3) + \"|\" + jog_2d(mat, 2, 3))
    dekhao(names[1] + \"|\" + (pts[0].x + pts[2].y) + \"|\" + pts.len)
}
";
    let (code, stdout) = run_both_opts("first_class_arrays", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "100|4|0|-10\n42|63|21\nSylhet|7|3\n");
}
