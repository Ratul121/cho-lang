# `cho-lang`

A clean Banglish (and Bangla Unicode!) systems programming language compiled from scratch in Rust **directly to raw x86-64 machine code** — zero LLVM, zero C transpiler, zero external assembler.

Targets **macOS x86_64** (Mach-O 64-bit) and **Linux x86_64** (ELF 64-bit relocatable `.o` **and** zero-linker `--standalone` static executables).

## What It Looks Like

```cho
ano "io"

kaj jog(a, b) {
    dao a + b
}

kaj shuru() {
    nam = nao("Tomar nam: ")
    boyosh = num("Boyosh: ")
    dekhao("Salam " + nam + "! Tomar boyosh " + boyosh + " bochor.")
    dekhao(jog(10, 32))
}
```

- **Auto-adopting types** — write `nam = "Ratul"` or `boyosh = 22` with zero type annotations, and untyped functions (`kaj jog(a, b) { dao a + b }`) specialize automatically for ints and strings!
- **First-class arrays** — array literals (`[1, 2, 3]`), repeat-fill (`[0; 6]`), nested 2D grids (`[[0; 6]; 6]`), `.len`, and auto-decay in calls and struct literals.
- **JS-style string `+` concatenation** — `"Salam " + nam + "! age=" + boyosh`.
- **Smart built-in `dekhao` / `দেখাও` & `lekho` / `লেখো`** — `dekhao(x)` prints with newline, `lekho(x)` prints inline (strings, ints, bools, pointers automatically — no `printf` or `%lld` needed!).
- **Auto-linking bundles** — `ano "db"` / `ano "sqlite"` auto-links `-lsqlite3` via `joro "sqlite3"`.

## Running & Building

```bash
# Install `cho` globally onto your PATH once
cargo install --path . --force

# Run a program directly
cho doura app.cho

# Type-check without building a binary
cho dekho app.cho

# Build a native binary
cho banao app.cho -o app

# Emit a relocatable ELF64 .o file to link with cc on a Linux x86_64 VPS
cho banao app.cho --target linux-x64 --emit-obj -o app.o

# Emit a 100% zero-linker static Linux ELF64 executable (no libc)
cho banao app.cho --target linux-x64 --standalone -o app_linux
```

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

## Keyword Reference

| Banglish | Bangla | Meaning |
| :--- | :--- | :--- |
| `dhor` | `ধরো` | mutable variable |
| `fix` | `স্থির` | immutable variable |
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

## Bundles (`std/`)

- `ano "io"` — `nao`, `num`, `nao_line`, `nao_shonkha` (`dekhao` & `lekho` are built-ins!)
- `ano "mem"` — `jomi`, `jomi_nao`, `jomi_shari`, `jomi_byte`, `jomi_faka`, `shari`, `faka`
- `ano "kotha"` — `lomba`, `shuru_hoy`, `kato`, `jora`, `borno`, `chinho` (clean Banglish strings)
- `ano "gonit"` — `boro`, `choto`, `porom`, `ghat`, `mod_ghat`, `goshagu`, `moulik` (math)
- `ano "db"` / `ano "sqlite"` — `kholo`, `bondho`, `chalao`, `khojo`, `porer`, `lekha`, `shonkha`, `thamao` (auto-links `sqlite3`)
- `ano "desh"` / `ano "bd"` — `taka` (BDT lakh/crore formatting), `phone_thik` (BD phone validator)
- `ano "str"` — C-string helpers (`str_len`, `str_eq`, `str_starts_with`, `str_concat`, `str_from_i64`)
- `ano "net"` — Cross-platform POSIX TCP sockets (`SO_REUSEPORT`, `O_NONBLOCK`, `TCP_NODELAY`)
- `ano "http"` — HTTP/1.1 request parser, keep-alive & JSON response builder
- `ano "thread"` — OS threads (`thread_start`, `thread_wait`, `cpu_count`), mutexes (`Tala`), plus built-in `atomic_add`
- `ano "poller"` — Cross-platform non-blocking event poller (`kqueue` on macOS, `epoll` on Linux)

## Running Tests

```bash
# Run the full test suite (unit + all integration suites)
cargo test

# Run an individual domain suite
cargo test --test language     # syntax, control flow, auto-types, Bangla Unicode
cargo test --test memory       # pointers, casts, structs, enums, arrays, defer, arena
cargo test --test stdlib       # FFI, io, str, bd, sqlite, net + http
cargo test --test codegen      # ABI, IR optimizer, regalloc, ELF64 & static Linux output
cargo test --test algorithms   # algorithmic programs verified under -O0 and -O1
cargo test --test diagnostics  # error codes, Banglish/Serious messages, malformed inputs
cargo test --test concurrency  # threads, LOCK XADD atomics, mutex, kqueue/epoll server
```
