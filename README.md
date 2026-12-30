<p align="center">
  <img src="public/assets/cover.png" alt="Cho — A Banglish Programming Language" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Ratul121/cho-lang/releases">
    <img src="https://img.shields.io/github/v/release/Ratul121/cho-lang?style=flat-square&color=38bdf8&labelColor=111119" alt="Latest Release" />
  </a>
  <a href="https://github.com/Ratul121/cho-lang/stargazers">
    <img src="https://img.shields.io/github/stars/Ratul121/cho-lang?style=flat-square&color=6366f1&labelColor=111119" alt="GitHub Stars" />
  </a>
  <img src="https://img.shields.io/badge/targets-macOS%20%7C%20Linux%20x86--64-a855f7?style=flat-square&labelColor=111119" alt="Targets: macOS | Linux x86-64" />
  <img src="https://img.shields.io/badge/backend-raw%20x86--64%20(zero%20LLVM)-38bdf8?style=flat-square&labelColor=111119" alt="Backend: raw x86-64 (zero LLVM)" />
</p>

<p align="center">
  A <strong>Banglish programming language</strong> that compiles directly to native <strong>x86-64 machine code</strong> for macOS and Linux — no VM, no interpreter, and no runtime overhead.
</p>

<p align="center">
  <a href="https://ratul121.github.io/cho-lang/">Website</a> &middot;
  <a href="https://ratul121.github.io/cho-lang/llms.txt">LLM Guide (<code>llms.txt</code>)</a> &middot;
  <a href="https://github.com/Ratul121/cho-lang/releases">Releases</a>
</p>

---

## Installation

`cho` ships as a **single self-contained binary** with the entire standard library built in.

### Option 1: One-Line Install *(Recommended — no Rust, no Cargo, no git)*
```bash
curl -fsSL https://raw.githubusercontent.com/Ratul121/cho-lang/main/install.sh | sh
```

### Option 2: Install via Cargo *(no git clone)*
```bash
cargo install --git https://github.com/Ratul121/cho-lang
```

### Option 3: Clone & Install *(includes `examples/`)*
```bash
git clone https://github.com/Ratul121/cho-lang.git
cd cho-lang
cargo install --path .
```

### System Linker *(for programs that link libc / sqlite3)*
- **macOS:** `xcode-select --install`
- **Linux:** `sudo apt install build-essential` *(not needed for `--standalone` Linux builds)*

### Verify Installation
```bash
cho --version
```

---

## Quick Start

Create `hello.cho`:

```cho
ano "io"

kaj jog(a, b) {
    dao a + b
}

kaj shuru() {
    nam = nao("Tomar nam: ")
    boyosh = num("Boyosh: ")
    dekhao("Salam " + nam + "! Tomar boyosh " + boyosh + " bochor.")
    dekhao("10 + 32 = " + jog(10, 32))
}
```

Run it with one command:

```bash
cho doura hello.cho
```

---

## CLI Reference (`cho`)

| Command | Aliases | What It Does |
| :--- | :--- | :--- |
| `cho doura <file.cho>` | `run`, `দৌড়া` | Compile and run immediately |
| `cho banao <file.cho>` | `build`, `বানাও` | Compile to a native executable |
| `cho dekho <file.cho>` | `check`, `দেখো` | Check syntax and types without creating a binary |

### Common Options

```bash
# Build to a specific output name
cho banao app.cho -o my_app

# Choose optimization level (-O1 is default)
cho banao app.cho -O0 -o my_app_debug
cho banao app.cho -O1 -o my_app

# Switch error messages from Banglish to English
cho dekho app.cho --serious

# Link an external C library manually
cho banao app.cho -l sqlite3 -o my_app

# Cross-compile an ELF64 object file for a Linux x86-64 VPS
cho banao app.cho --target linux-x64 --emit-obj -o app.o

# Emit a zero-linker static Linux x86-64 executable (no libc)
cho banao app.cho --target linux-x64 --standalone -o app_linux
```

---

## Language Documentation

### 1. Variables, Types & Printing

Variables automatically adopt the type of their value. Use `dhor` for mutable variables and `fix` for constants.

```cho
kaj shuru() {
    nam = "Ratul"        // inferred as str
    boyosh = 22          // inferred as i64
    ok = sotto           // inferred as bool

    dhor score = 80      // mutable
    score += 15
    fix desh = "BD"      // constant (cannot be reassigned)

    // JS-style `+` string concatenation
    dekhao("Salam " + nam + "! Score: " + score + ", Ok: " + ok)

    // `dekhao` adds a newline; `lekho` prints inline
    lekho("Desh: ")
    dekhao(desh)
}
```

**Explicit primitive types (optional):** `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`, `bool`, `str`, `nai` (void/null), `*T` (pointer), `[T; N]` (fixed array).

---

### 2. Conditions & Loops

Booleans are `sotto` (true) and `mittha` (false). Newlines are optional (Go-style).

```cho
kaj shuru() {
    marks = 82
    jodi marks >= 80 {
        dekhao("A+")
    } na jodi marks >= 70 {
        dekhao("A")
    } na {
        dekhao("F")
    }

    // `joto` = while loop
    dhor i = 1
    dhor sum = 0
    joto i <= 10 {
        sum += i
        i += 1
    }
    dekhao("Sum: " + sum)

    // `ghur` = loop, `cholo` = continue, `tham` = break
    dhor n = 0
    ghur {
        n += 1
        jodi n > 5 { tham }
        jodi n == 3 { cholo }
        dekhao(n)
    }
}
```

---

### 3. Functions

Every program starts at `kaj shuru()`. Untyped functions automatically specialize for the types you pass (polymorphism).

```cho
// Works with both integers and strings!
kaj jog(a, b) {
    dao a + b
}

kaj fib(n) {
    jodi n <= 1 { dao n }
    dao fib(n - 1) + fib(n - 2)
}

kaj shuru() {
    dekhao(jog(10, 32))              // 42
    dekhao(jog("Bangla", "desh"))    // Bangladesh
    dekhao(fib(10))                  // 55
}
```

---

### 4. Arrays (1D, 2D, Repeat-Fill & `.len`)

```cho
kaj sum_grid(m, rows, cols) {
    dhor total = 0
    dhor r = 0
    joto r < rows {
        dhor c = 0
        joto c < cols {
            total += m[r][c]
            c += 1
        }
        r += 1
    }
    dao total
}

kaj shuru() {
    nums = [10, 20, 30, 40]        // 1D literal
    zeros = [0; 6]                 // repeat-fill: 6 zeros
    neg = [-1; 4]                  // repeat-fill: [-1, -1, -1, -1]
    cities = ["Dhaka", "Sylhet"]   // string array

    mat = [                        // 2D literal
        [1, 2, 3],
        [4, 5, 6],
    ]
    grid = [[0; 4]; 4]             // 4x4 zero-initialized 2D grid
    grid[2][1] = 42

    dekhao("len=" + nums.len + ", mat=" + sum_grid(mat, 2, 3))
    dekhao("grid[2][1]=" + grid[2][1] + ", city=" + cities[0])
}
```

Arrays automatically decay to pointers when passed to functions or stored in structs.

---

### 5. Structs, Enums & Pointers

```cho
rup Bindu {
    x: i64,
    y: i64,
}

jat Status {
    Ok = 200,
    Created,        // 201
    NotFound = 404,
}

kaj sorao(p: *Bindu, dx: i64, dy: i64) {
    p.x += dx       // auto-deref on struct pointers
    p.y += dy
}

kaj shuru() {
    dhor p = Bindu { x: 10, y: 20 }
    sorao(&p, 5, -3)
    dekhao(p.x + ", " + p.y + " (" + sizeof(Bindu) + " bytes)")

    pts = [Bindu { x: 1, y: 2 }, Bindu { x: 3, y: 4 }]
    dekhao(pts.len)

    s = Status.Created
    dekhao(s as i64) // 201
}
```

Use `&x` to take an address, `*p` to dereference, `as` to cast, and `sizeof(T)` for byte size.

---

### 6. Scope Cleanup (`shesh`) & Arenas

`shesh` schedules a statement or block to run in LIFO order whenever the current scope exits (even on early `dao` or `tham`).

```cho
ano "mem"

kaj shuru() {
    a = jomi(4096)
    shesh jomi_faka(&a)     // guaranteed cleanup

    arr = jomi_shari(&a, 10)
    arr[0] = 42
    dekhao(arr[0])
}
```

---

### 7. Concurrency & Atomics

`cho-lang` supports native OS threads, mutexes (`Tala`), hardware `LOCK XADD` atomics (`atomic_add`), and cross-platform non-blocking I/O (`kqueue` on macOS, `epoll` on Linux).

```cho
ano "thread"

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

kaj shuru() {
    dhor ctx = Ctx { counter: 0 }
    dhor tids = [0; 4]
    dhor i = 0
    joto i < 4 {
        tids[i] = thread_start(&worker, (&ctx) as *u8)
        i += 1
    }
    i = 0
    joto i < 4 {
        thread_wait(tids[i])
        i += 1
    }
    dekhao("Total: " + ctx.counter) // 400000
}
```

For high-throughput network servers, combine `ano "thread"`, `ano "poller"`, `tcp_listen_reuse` (`SO_REUSEPORT`), and `http_send_keepalive_json` — see [examples/13_concurrent_server.cho](examples/13_concurrent_server.cho).

---

### 8. Bangla Unicode Support

Write full programs using Bangla keywords, identifiers, and digits (`০`–`৯`):

```cho
গঠন ছাত্র {
    নাম: str,
    নম্বর: i64,
}

কাজ শুরু() {
    স = ছাত্র { নাম: "রাতুল", নম্বর: ৯২ }
    যদি স.নম্বর >= ৮০ {
        দেখাও(স.নাম + ": A+")
    }
}
```

---

### 9. C Interop (`baire` & `joro`)

```cho
joro "sqlite3"    // auto-links -lsqlite3
baire "puts" kaj c_puts(s: *u8) -> i32

kaj shuru() {
    c_puts("Called directly from libc!")
}
```

---

## Keyword Reference

| Banglish | Bangla | Meaning |
| :--- | :--- | :--- |
| `dhor` | `ধরো` | mutable variable |
| `fix` | `স্থির` | immutable variable (constant) |
| `kaj` | `কাজ` | function |
| `dao` | `ফেরত` | return |
| `jodi` / `na` | `যদি` / `নাহলে` | if / else |
| `joto` | `যতক্ষণ` | while loop |
| `ghur` | `ঘুরো` | loop |
| `tham` / `cholo` | `থামো` / `চলতে_থাক` | break / continue |
| `rup` / `jat` | `গঠন` / `ধরন` | struct / enum |
| `shesh` | `শেষে` | defer (LIFO scope cleanup) |
| `baire` | `বাইরে` | extern C declaration |
| `joro` | `জোড়ো` | auto-link C library |
| `ano` | `আনো` | import module or bundle |
| `shuru` | `শুরু` | entry point (`main`) |
| `sotto` / `mittha` / `nai` | `সত্য` / `সত্যি` / `মিথ্যা` / `খালি` | true / false / null or void |

---

## Standard Library (`ano "<bundle>"`)

Built-in (no import needed): `dekhao(x)` (print + newline), `lekho(x)` (print inline), `atomic_add(&val, delta)`, `sizeof(T)`.

| Bundle | Import | Functions |
| :--- | :--- | :--- |
| **I/O** | `ano "io"` | `nao(prompt)`, `num(prompt)`, `nao_line(buf, cap)`, `nao_shonkha()` |
| **Memory / Arena** | `ano "mem"` | `jomi(cap)`, `jomi_nao(&a, size)`, `jomi_shari(&a, n)`, `jomi_byte(&a, n)`, `jomi_reset(&a)`, `jomi_faka(&a)`, `shari(size)`, `faka(ptr)` |
| **Strings (Banglish)** | `ano "kotha"` | `lomba(s)`, `shuru_hoy(s, prefix)`, `kato(&a, s, start, len)`, `jora(&a, x, y)`, `borno(s, i)`, `chinho(&a, n)` |
| **Math** | `ano "gonit"` | `boro(a, b)`, `choto(a, b)`, `porom(x)`, `ghat(base, exp)`, `mod_ghat(b, e, m)`, `goshagu(a, b)`, `moulik(n)` |
| **SQLite** *(auto-links `sqlite3`)* | `ano "sqlite"` / `ano "db"` | `kholo(path)`, `bondho(db)`, `chalao(db, sql)`, `khojo(db, sql)`, `porer(q)`, `lekha(q, col)`, `shonkha(q, col)`, `thamao(q)` |
| **Bangladesh Utils** | `ano "desh"` / `ano "bd"` | `taka(&a, amount)` (lakh/crore BDT format), `phone_thik(phone)` (`01[3-9]XXXXXXXX` validator) |
| **C Strings** | `ano "str"` | `str_len(s)`, `str_eq(a, b)`, `str_starts_with(s, p)`, `str_copy_slice(&a, s, start, len)`, `str_concat(&a, x, y)`, `str_from_i64(&a, n)` |
| **TCP Networking** | `ano "net"` | `tcp_listen(port)`, `tcp_listen_reuse(port)`, `tcp_accept(fd)`, `tcp_read(fd, buf, cap)`, `tcp_write(fd, buf, len)`, `tcp_close(fd)`, `tcp_set_nonblock(fd)`, `tcp_set_nodelay(fd)`, `tcp_set_nosigpipe(fd)`, `ignore_sigpipe()` |
| **HTTP/1.1** | `ano "http"` | `http_parse_req(&a, raw, len)`, `http_send_json(fd, &a, code, body)`, `http_send_keepalive_json(fd, &a, code, body)`, `http_send_text(fd, &a, code, body)`, `http_send_response(...)` |
| **Threads & Mutex** | `ano "thread"` | `cpu_count()`, `thread_start(&fn, arg)` (`kaj_chalao`), `thread_wait(tid)` (`opekkha`), `thread_sleep_ms(ms)` (`ghum`), `Tala` mutex: `tala_banao(&t)`, `tala_lagao(&t)`, `tala_kholo(&t)`, `tala_faka(&t)` |
| **Event Poller** | `ano "poller"` | `poller_banao()`, `poller_joro(pfd, fd)`, `poller_bad(pfd, fd)`, `poller_opekkha(pfd, out_fds, max, timeout_ms)`, `poller_bondho(pfd)` (`kqueue` on macOS, `epoll` on Linux) |

---

## Examples (`examples/`)

Run any example with `cho doura examples/<file>.cho`:

| # | File | What It Teaches |
| :--- | :--- | :--- |
| 01 | `01_hello.cho` | `dekhao`, `lekho`, `dhor`, `fix`, auto-types, `+` string concat |
| 02 | `02_conditions_and_loops.cho` | `jodi`/`na`, `sotto`/`mittha`, `joto`, `ghur`, `tham`, `cholo` |
| 03 | `03_functions.cho` | Auto-adopting polymorphic functions & recursion |
| 04 | `04_arrays.cho` | 1D/2D array literals, repeat-fill `[0; 5]`, `.len`, passing arrays |
| 05 | `05_structs_and_enums.cho` | `rup` structs, `jat` enums, struct arrays, pointer auto-deref, `sizeof` |
| 06 | `06_defer_and_memory.cho` | `shesh` LIFO cleanup & `ano "mem"` Arena allocator |
| 07 | `07_strings_and_math.cho` | `ano "kotha"` string helpers & `ano "gonit"` math helpers |
| 08 | `08_user_input.cho` | Interactive `nao` / `num` console input (`ano "io"`) |
| 09 | `09_bangladesh_utils.cho` | BDT lakh/crore `taka` formatting & `phone_thik` validator (`ano "desh"`) |
| 10 | `10_sqlite_database.cho` | Auto-linked SQLite create/insert/query/aggregate (`ano "sqlite"`) |
| 11 | `11_bangla_unicode.cho` | Full Bangla Unicode keywords, identifiers, structs & digits (`০`–`৯`) |
| 12 | `12_rest_api_server.cho` | Native HTTP/1.1 JSON API server with SQLite & per-request Arena |
| 13 | `13_concurrent_server.cho` | Multi-core `SO_REUSEPORT` + `kqueue`/`epoll` + keep-alive HTTP server |
