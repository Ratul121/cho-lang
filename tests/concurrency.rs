mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread;
use std::time::Duration;

use cho::codegen::Target;
use cho::{compile_file_to_binary, CompileOptions};
use common::{run_both_opts, temp_dir};

#[test]
fn threads_parallel_atomic_add() {
    let src = "\
ano \"thread\"

rup Ctx {
    counter: i64,
}

kaj worker(raw: *u8) -> *u8 {
    fix ctx = raw as *Ctx
    dhor i = 0
    joto i < 100000 {
        atomic_add(&ctx.counter, 1)
        i += 1
    }
    dao nai
}

kaj shuru() -> i32 {
    dhor ctx = Ctx { counter: 0 }
    dhor tids = [0; 8]
    dhor i = 0
    joto i < 8 {
        tids[i] = thread_start(&worker, (&ctx) as *u8)
        i += 1
    }
    i = 0
    joto i < 8 {
        thread_wait(tids[i])
        i += 1
    }
    dekhao(ctx.counter)
    dao 0
}
";
    let (code, stdout) = run_both_opts("atomic_threads", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "800000\n");
}

#[test]
fn mutex_tala_protects_shared_state() {
    let src = "\
ano \"thread\"

rup Shared {
    lock: Tala,
    total: i64,
}

kaj worker(raw: *u8) -> *u8 {
    fix s = raw as *Shared
    dhor i = 0
    joto i < 50000 {
        tala_lagao(&s.lock)
        s.total += 1
        tala_kholo(&s.lock)
        i += 1
    }
    dao nai
}

kaj shuru() -> i32 {
    dhor s: Shared
    tala_banao(&s.lock)
    shesh tala_faka(&s.lock)
    s.total = 0

    dhor tids = [0; 4]
    dhor i = 0
    joto i < 4 {
        tids[i] = thread_start(&worker, (&s) as *u8)
        i += 1
    }
    i = 0
    joto i < 4 {
        thread_wait(tids[i])
        i += 1
    }
    dekhao(s.total)
    dao 0
}
";
    let (code, stdout) = run_both_opts("mutex_tala", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "200000\n");
}

fn read_http_response(stream: &mut TcpStream) -> String {
    let mut buf = [0u8; 4096];
    let mut data = Vec::new();
    loop {
        let n = stream.read(&mut buf).expect("read http response");
        assert!(n > 0, "unexpected EOF reading keep-alive response");
        data.extend_from_slice(&buf[..n]);
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let hdr = std::str::from_utf8(&data[..pos]).unwrap();
            let content_len: usize = hdr
                .lines()
                .find_map(|l| {
                    let lower = l.to_ascii_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse().ok())
                })
                .unwrap_or(0);
            let total_needed = pos + 4 + content_len;
            if data.len() >= total_needed {
                return String::from_utf8_lossy(&data[..total_needed]).to_string();
            }
        }
    }
}

#[test]
fn concurrent_kqueue_multi_reactor_http_stress() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        listener.local_addr().unwrap().port()
    };

    let src = format!(
        "\
ano \"mem\"
ano \"str\"
ano \"net\"
ano \"http\"
ano \"thread\"
ano \"poller\"

rup ServerCtx {{
    port: i32,
    total_reqs: i64,
}}

kaj worker_loop(raw_ctx: *u8) -> *u8 {{
    fix ctx = raw_ctx as *ServerCtx
    fix srv = tcp_listen_reuse(ctx.port)
    jodi srv < 0 {{ dao nai }}
    shesh tcp_close(srv)

    fix pfd = poller_banao()
    jodi pfd < 0 {{ dao nai }}
    shesh poller_bondho(pfd)
    poller_joro(pfd, srv)

    dhor a = jomi(65536)
    shesh jomi_faka(&a)

    dhor ready: [i32; 256]
    dhor buf: [u8; 4096]

    ghur {{
        fix n = poller_opekkha(pfd, ready as *i32, 256, 100)
        dhor i = 0
        joto i < n {{
            fix fd = ready[i]
            jodi fd == srv {{
                ghur {{
                    fix c = tcp_accept(srv)
                    jodi c < 0 {{ tham }}
                    tcp_set_nonblock(c)
                    tcp_set_nodelay(c)
                    tcp_set_nosigpipe(c)
                    poller_joro(pfd, c)
                }}
            }} na {{
                fix r = tcp_read(fd, buf as *u8, 4095)
                jodi r <= 0 {{
                    poller_bad(pfd, fd)
                    tcp_close(fd)
                    i += 1
                    cholo
                }}
                buf[r as usize] = 0 as u8
                jomi_reset(&a)

                fix req = http_parse_req(&a, buf as *u8, r)
                fix req_id = atomic_add(&ctx.total_reqs, 1) + 1

                jodi str_eq(req.path, \"/stats\") {{
                    dhor body = str_concat(&a, \"{{\\\"requests\\\":\", str_from_i64(&a, req_id))
                    body = str_concat(&a, body, \"}}\")
                    http_send_keepalive_json(fd, &a, 200, body)
                }} na {{
                    http_send_keepalive_json(fd, &a, 200, \"{{\\\"ok\\\":true}}\")
                }}
            }}
            i += 1
        }}
    }}
    dao nai
}}

kaj shuru() -> i32 {{
    ignore_sigpipe()
    dhor ctx = ServerCtx {{ port: {port}, total_reqs: 0 }}
    dhor tids = [0; 4]
    dhor i = 0
    joto i < 4 {{
        tids[i] = thread_start(&worker_loop, (&ctx) as *u8)
        i += 1
    }}
    i = 0
    joto i < 4 {{
        thread_wait(tids[i])
        i += 1
    }}
    dao 0
}}
"
    );

    let dir = temp_dir("multi_reactor");
    let src_path = dir.join("srv.cho");
    let bin_path = dir.join("srv");
    std::fs::write(&src_path, src).unwrap();

    let mut opts = CompileOptions::default();
    opts.opt_level = 1;
    compile_file_to_binary(&src_path, &bin_path, &opts)
        .expect("compile multi-reactor server");

    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let _child = ChildGuard(Command::new(&bin_path).spawn().expect("spawn server"));

    // Wait for server to bind
    let mut ready = false;
    for _ in 0..120 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert!(ready, "multi-reactor server did not start on port {}", port);

    // Blast with 8 concurrent threads x 1,250 keep-alive requests = 10,000 requests
    let mut handles = Vec::new();
    for _ in 0..8 {
        handles.push(thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
            let _ = stream.set_nodelay(true);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let req = b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: keep-alive\r\n\r\n";
            for _ in 0..1250 {
                stream.write_all(req).expect("write req");
                let resp = read_http_response(&mut stream);
                assert!(resp.contains("200 OK") && resp.contains("{\"ok\":true}"), "bad resp: {}", resp);
            }
        }));
    }
    for h in handles {
        h.join().expect("client thread panicked");
    }

    // Check /stats == 10001
    let mut stats_stream = TcpStream::connect(("127.0.0.1", port)).expect("connect stats");
    let _ = stats_stream.set_read_timeout(Some(Duration::from_secs(5)));
    stats_stream
        .write_all(b"GET /stats HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let stats_resp = read_http_response(&mut stats_stream);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        stats_resp.contains("\"requests\":10001"),
        "expected 10001 total requests, got: {}",
        stats_resp
    );
}

#[test]
fn cross_emit_linux_epoll_and_threads_elf64() {
    let src = "\
ano \"net\"
ano \"thread\"
ano \"poller\"

kaj w(arg: *u8) -> *u8 {
    fix srv = tcp_listen_reuse(8080)
    fix pfd = poller_banao()
    poller_joro(pfd, srv)
    dhor fds: [i32; 16]
    poller_opekkha(pfd, fds as *i32, 16, 10)
    poller_bondho(pfd)
    dao nai
}

kaj shuru() -> i32 {
    fix t = thread_start(&w, nai)
    thread_wait(t)
    dao 0
}
";
    let dir = temp_dir("elf64_epoll");
    let src_path = dir.join("epoll_srv.cho");
    let obj_path = dir.join("epoll_srv.o");
    std::fs::write(&src_path, src).unwrap();

    let mut opts = CompileOptions::default();
    opts.target = Target::LinuxX64;
    opts.emit_obj_only = true;
    compile_file_to_binary(&src_path, &obj_path, &opts)
        .expect("cross-emit epoll/threads to ELF64");

    let out = Command::new("/usr/bin/objdump")
        .args(["-h", "-r"])
        .arg(&obj_path)
        .output()
        .expect("run objdump");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("pthread_create"), "missing pthread_create:\n{}", text);
    assert!(text.contains("epoll_create1"), "missing epoll_create1:\n{}", text);
    assert!(text.contains("epoll_ctl"), "missing epoll_ctl:\n{}", text);
    assert!(text.contains("epoll_wait"), "missing epoll_wait:\n{}", text);
    assert!(text.contains("fcntl"), "missing fcntl:\n{}", text);
    assert!(!text.contains("kqueue"), "unexpected kqueue in Linux ELF:\n{}", text);
}
