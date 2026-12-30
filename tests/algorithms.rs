mod common;

use common::run_both_opts;

#[test]
fn quicksort() {
    let src = "\
ano \"io\"
ano \"mem\"

kaj swap_i64(arr: *i64, i: i64, j: i64) -> nai {
    fix tmp = arr[i]
    arr[i] = arr[j]
    arr[j] = tmp
}

kaj partition(arr: *i64, lo: i64, hi: i64) -> i64 {
    fix pivot = arr[hi]
    dhor i = lo - 1
    dhor j = lo
    joto j < hi {
        jodi arr[j] <= pivot {
            i += 1
            swap_i64(arr, i, j)
        }
        j += 1
    }
    swap_i64(arr, i + 1, hi)
    dao i + 1
}

kaj quicksort(arr: *i64, lo: i64, hi: i64) -> nai {
    jodi lo < hi {
        fix p = partition(arr, lo, hi)
        quicksort(arr, lo, p - 1)
        quicksort(arr, p + 1, hi)
    }
}

kaj shuru() -> i32 {
    dhor arena = arena_banao(4096)
    shesh arena_faka(&arena)
    fix arr = arena_alloc(&arena, 80) as *i64
    arr[0] = 42; arr[1] = -5; arr[2] = 99; arr[3] = 1; arr[4] = 15
    arr[5] = 3; arr[6] = 88; arr[7] = 12; arr[8] = 5; arr[9] = 0
    quicksort(arr, 0, 9)
    dhor i: i64 = 0
    joto i < 10 {
        dekhao(\"%lld,\", arr[i])
        i += 1
    }
    dao 0
}
";
    let (code, stdout) = run_both_opts("quicksort", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "-5,0,1,3,5,12,15,42,88,99,");
}

#[test]
fn linked_list_reverse() {
    let src = "\
ano \"io\"
ano \"mem\"

rup Node { val: i64, next: *Node }

kaj push(a: *Arena, h: *Node, v: i64) -> *Node {
    fix n = arena_alloc(a, sizeof(Node)) as *Node
    n.val = v
    n.next = h
    dao n
}

kaj rev(h: *Node) -> *Node {
    dhor prev: *Node = nai
    dhor cur = h
    joto cur != nai {
        fix nxt = cur.next
        cur.next = prev
        prev = cur
        cur = nxt
    }
    dao prev
}

kaj shuru() -> i32 {
    dhor a = arena_banao(2048)
    shesh arena_faka(&a)
    dhor h: *Node = nai
    h = push(&a, h, 4)
    h = push(&a, h, 3)
    h = push(&a, h, 2)
    h = push(&a, h, 1)
    h = rev(h)
    dhor c = h
    joto c != nai {
        dekhao(\"%lld\", c.val)
        c = c.next
    }
    dao 0
}
";
    let (code, stdout) = run_both_opts("linked_list", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "4321");
}

#[test]
fn sieve_of_eratosthenes() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    dhor comp: [u8; 500]
    dhor p: i64 = 2
    joto p * p < 500 {
        jodi (comp[p] as i64) == 0 {
            dhor m = p * p
            joto m < 500 {
                comp[m] = 1 as u8
                m += p
            }
        }
        p += 1
    }
    dhor cnt: i64 = 0
    dhor i: i64 = 2
    joto i < 500 {
        jodi (comp[i] as i64) == 0 {
            cnt += 1
        }
        i += 1
    }
    dekhao(\"%lld\\n\", cnt)
    dao 0
}
";
    let (code, stdout) = run_both_opts("sieve", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "95\n");
}

#[test]
fn ackermann_and_mutual_recursion() {
    let src = "\
ano \"io\"

kaj ack(m: i64, n: i64) -> i64 {
    jodi m == 0 { dao n + 1 }
    jodi n == 0 { dao ack(m - 1, 1) }
    dao ack(m - 1, ack(m, n - 1))
}

kaj is_even(n: i64) -> bool {
    jodi n == 0 { dao sotto }
    dao is_odd(n - 1)
}

kaj is_odd(n: i64) -> bool {
    jodi n == 0 { dao mittha }
    dao is_even(n - 1)
}

kaj shuru() -> i32 {
    dekhao(\"%lld %d %d\\n\", ack(3, 4), is_even(42) as i32, is_odd(41) as i32)
    dao 0
}
";
    let (code, stdout) = run_both_opts("ack_mutual", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "125 1 1\n");
}

#[test]
fn nested_loops_regalloc() {
    let src = "\
ano \"io\"

kaj helper(a: i64, b: i64) -> i64 { dao a * b }

kaj shuru() -> i32 {
    dhor total: i64 = 0
    dhor i: i64 = 1
    joto i <= 5 {
        dhor j: i64 = 1
        joto j <= 5 {
            dhor k: i64 = 1
            joto k <= 5 {
                jodi k == 3 {
                    k += 1
                    cholo
                }
                jodi k == 5 {
                    tham
                }
                total += helper(i + j, k)
                k += 1
            }
            j += 1
        }
        i += 1
    }
    dekhao(\"%lld\\n\", total)
    dao 0
}
";
    let (code, stdout) = run_both_opts("nested_loops", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "1050\n");
}

#[test]
fn matrix_multiply_3x3() {
    let src = "\
ano \"io\"

kaj shuru() -> i32 {
    dhor a: [i64; 9]
    dhor b: [i64; 9]
    dhor c: [i64; 9]
    dhor i: i64 = 0
    joto i < 9 {
        a[i] = i + 1
        b[i] = 9 - i
        i += 1
    }
    dhor r: i64 = 0
    joto r < 3 {
        dhor col: i64 = 0
        joto col < 3 {
            dhor sum: i64 = 0
            dhor k: i64 = 0
            joto k < 3 {
                sum += a[r * 3 + k] * b[k * 3 + col]
                k += 1
            }
            c[r * 3 + col] = sum
            col += 1
        }
        r += 1
    }
    dekhao(\"%lld %lld %lld\\n\", c[0], c[4], c[8])
    dao 0
}
";
    let (code, stdout) = run_both_opts("matmul", src);
    assert_eq!(code, 0);
    assert_eq!(stdout, "30 69 90\n");
}
