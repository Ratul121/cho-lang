mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread;
use std::time::Duration;

use cho::{compile_file_to_binary, CompileOptions};
use common::{compile_and_run, compile_and_run_stdin, run_both_opts, temp_dir};

#[test]
fn ffi_write_salam_duniya() {
    let src = "\
baire kaj write(fd: i32, buf: *u8, len: usize) -> i64

kaj shuru() -> i32 {
    write(1, \"Salam Duniya!\\n\", 14)
    dao 0
}
";
    let (code, stdout) = compile_and_run("write_salam", src, 0);
    assert_eq!(code, 0);
    assert_eq!(stdout, "Salam Duniya!\n");
}

#[test]
fn ffi_variadic_printf() {
    let src = "\
baire kaj printf(fmt: *u8, ...) -> i32

kaj shuru() -> i32 {
    printf(\"val=%lld sum=%lld\\n\", 10, 32)
    dao 0
}
";
    let (code, stdout) = compile_and_run("printf_var", src, 0);
    assert_eq!(code, 0);
    assert_eq!(stdout, "val=10 sum=32\n");
}

#[test]
fn variadic_printf_7_8_9_args() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    dekhao(\"%lld %lld %lld %lld %lld %lld\\n\", 1, 2, 3, 4, 5, 6)
    dekhao(\"%lld %lld %lld %lld %lld %lld %lld\\n\", 1, 2, 3, 4, 5, 6, 7)
    dekhao(\"%lld %lld %lld %lld %lld %lld %lld %lld\\n\", 1, 2, 3, 4, 5, 6, 7, 8)
    dao 0
}
";
    let (code, stdout) = run_both_opts("printf_var_many", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "1 2 3 4 5 6\n1 2 3 4 5 6 7\n1 2 3 4 5 6 7 8\n");
}

#[test]
fn str_edge_cases() {
    let src = "\
ano \"io\"
ano \"mem\"
ano \"str\"

kaj shuru() -> i32 {
    dhor a = arena_banao(4096)
    shesh arena_faka(&a)

    fix s0 = str_from_i64(&a, 0)
    fix sneg = str_from_i64(&a, -9876543210)
    fix empty = \"\"
    dekhao(\"%zu|%s|%s|%d|%d\\n\",
        str_len(empty),
        s0,
        sneg,
        str_starts_with(\"bangladesh\", \"bangla\") as i32,
        str_eq(\"cho\", \"cho\") as i32
    )
    dao 0
}
";
    let (code, stdout) = run_both_opts("str_edges", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "0|0|-9876543210|1|1\n");
}

#[test]
fn sqlite_full_crud() {
    let src = "\
ano \"io\"
ano \"sqlite\"

kaj shuru() -> i32 {
    fix db = db_kholo(\":memory:\")
    jodi db == nai { dao 1 }
    shesh db_bondho(db)

    sql_chalao(db, \"CREATE TABLE users (id INT, nam TEXT, taka INT);\")
    sql_chalao(db, \"INSERT INTO users VALUES (1,'Ratul',100),(2,'Sadia',200),(3,'Karim',50);\")
    sql_chalao(db, \"UPDATE users SET taka = 150 WHERE id = 1;\")
    sql_chalao(db, \"DELETE FROM users WHERE id = 3;\")

    fix q = query_banao(db, \"SELECT nam, taka FROM users ORDER BY taka DESC;\")
    jodi q == nai { dao 2 }
    shesh query_shesh(q)

    joto porer_row(q) {
        dekhao(\"%s=%d;\", row_lekha(q, 0), row_shonkha(q, 1))
    }
    dao 0
}
";
    let (code, stdout) = run_both_opts("sqlite_crud", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "Sadia=200;Ratul=150;");
}

#[test]
fn modules_and_bd_stdlib() {
    let src = "\
ano \"std/io\"
ano \"std/mem\"
ano \"std/str\"
ano \"std/bd\"

kaj shuru() -> i32 {
    dhor arena = arena_banao(4096)
    shesh arena_faka(&arena)

    fix t1 = bd_format_taka(&arena, 500)
    fix t2 = bd_format_taka(&arena, 1500)
    fix t3 = bd_format_taka(&arena, 1234567)
    fix t4 = bd_format_taka(&arena, 10000000)
    printf(\"%s|%s|%s|%s|\", t1, t2, t3, t4)

    jodi bd_valid_phone(\"01712345678\") && !bd_valid_phone(\"01212345678\") {
        printf(\"OK\")
    }
    dao 0
}
";
    let (code, stdout) = compile_and_run("bd_stdlib", src, 0);
    assert_eq!(code, 0);
    assert_eq!(stdout, "500 BDT|1,500 BDT|12,34,567 BDT|1,00,00,000 BDT|OK");
}

#[test]
fn live_native_http_server() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        listener.local_addr().unwrap().port()
    };
    let src = format!(
        "\
ano \"std/mem\"
ano \"std/str\"
ano \"std/net\"
ano \"std/http\"

kaj handle_client(client_fd: i32) -> nai {{
    shesh tcp_close(client_fd)
    dhor req_arena = arena_banao(8192)
    shesh arena_faka(&req_arena)

    dhor buf: [u8; 2048]
    fix n = tcp_read(client_fd, buf as *u8, 2047)
    jodi n <= 0 {{
        dao
    }}
    buf[n as usize] = 0 as u8
    fix req = http_parse_req(&req_arena, buf as *u8, n)

    jodi str_eq(req.path, \"/cha\") {{
        http_send_json(client_fd, &req_arena, 200, \"{{\\\"cha\\\":\\\"ready\\\"}}\")
    }} na jodi str_eq(req.path, \"/health\") {{
        http_send_json(client_fd, &req_arena, 200, \"{{\\\"ok\\\":true}}\")
    }} na {{
        http_send_json(client_fd, &req_arena, 404, \"{{\\\"err\\\":\\\"not_found\\\"}}\")
    }}
}}

kaj shuru() -> i32 {{
    fix srv = tcp_listen({port})
    jodi srv < 0 {{
        dao 1
    }}
    shesh tcp_close(srv)

    dhor count = 0
    joto count < 3 {{
        fix c = tcp_accept(srv)
        jodi c < 0 {{
            cholo
        }}
        handle_client(c)
        count += 1
    }}
    dao 0
}}
"
    );

    let dir = temp_dir("http_server");
    let src_path = dir.join("srv.cho");
    let bin_path = dir.join("srv");
    std::fs::write(&src_path, src).unwrap();

    compile_file_to_binary(&src_path, &bin_path, &CompileOptions::default())
        .expect("compile http server");

    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let mut child = ChildGuard(Command::new(&bin_path).spawn().expect("spawn http server"));

    let send_get = |path: &str| -> String {
        let mut last_err = None;
        for _ in 0..120 {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let req = format!(
                        "GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                        path
                    );
                    stream.write_all(req.as_bytes()).unwrap();
                    let mut resp = String::new();
                    stream.read_to_string(&mut resp).unwrap();
                    return resp;
                }
                Err(e) => {
                    last_err = Some(e);
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
        panic!("failed to connect to cho-lang HTTP server: {:?}", last_err);
    };

    let r1 = send_get("/cha");
    let r2 = send_get("/health");
    let r3 = send_get("/missing");

    let status = child.0.wait().expect("wait http server");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(status.code(), Some(0));
    assert!(r1.contains("200 OK") && r1.contains("{\"cha\":\"ready\"}"), "r1: {}", r1);
    assert!(r2.contains("200 OK") && r2.contains("{\"ok\":true}"), "r2: {}", r2);
    assert!(r3.contains("404 Not Found") && r3.contains("{\"err\":\"not_found\"}"), "r3: {}", r3);
}

#[test]
fn sqlite3_bundle_auto_links() {
    let src = "\
ano \"sqlite\"

kaj shuru() {
    db = kholo(\":memory:\")
    jodi db == nai { dao 1 }
    shesh bondho(db)
    chalao(db, \"CREATE TABLE cha_menu (item TEXT, dam INT);\")
    chalao(db, \"INSERT INTO cha_menu VALUES ('Rong Cha', 15), ('Dudh Cha', 20), ('Malai Cha', 40);\")
    q = khojo(db, \"SELECT item, dam FROM cha_menu;\")
    jodi q == nai { dao 2 }
    shesh thamao(q)
    joto porer(q) {
        dekhao(lekha(q, 0) + \": \" + shonkha(q, 1) + \" taka\")
    }
}
";
    let (code, stdout) = compile_and_run("sqlite_autolink", src, 0);
    assert_eq!(code, 0);
    assert_eq!(stdout, "Rong Cha: 15 taka\nDudh Cha: 20 taka\nMalai Cha: 40 taka\n");
}

#[test]
fn io_bundle_stdin_stdout() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    dhor nam: [u8; 64]
    nao_line(nam as *u8, 64)
    fix boyosh = nao_shonkha()
    dekhao(\"Salam %s! Boyosh: %lld\\n\", nam as *u8, boyosh)
    dao 0
}
";
    let (code, stdout) = compile_and_run_stdin("io_stdin_stdout", src, b"Ratul\n25\n");
    assert_eq!(code, 0);
    assert_eq!(stdout, "Salam Ratul! Boyosh: 25\n");
}
