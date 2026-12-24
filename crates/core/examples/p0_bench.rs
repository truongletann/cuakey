//! P0 baseline benchmark & spec 4.1 replay audit (no behavior changes).
//! Run release: `cargo run --release -p cua-core --example p0_bench`

use std::hint::black_box;
use std::time::Instant;

use cua_core::{Action, Engine};

fn apply(screen: &mut Vec<char>, a: &Action, k: char) {
    let tail: String = screen
        .iter()
        .rev()
        .take(a.delete)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert_eq!(
        tail, a.removed,
        "Action.removed mismatch: screen tail {tail:?} != removed {:?}",
        a.removed
    );
    for _ in 0..a.delete {
        screen.pop();
    }
    screen.extend(a.insert.chars());
    if a.pass {
        match k {
            '<' => {
                screen.pop();
            }
            '~' => {}
            c => screen.push(c),
        }
    }
}

fn replay(keys: &str) -> String {
    let mut e = Engine::new();
    let mut screen: Vec<char> = Vec::new();
    for k in keys.chars() {
        let a = match k {
            '<' => e.backspace(),
            '~' => e.escape(),
            c => e.press(c),
        };
        apply(&mut screen, &a, k);
    }
    screen.into_iter().collect()
}

fn bench_group(name: &str, inputs: &[&str], reps: usize) {
    let mut samples_ns: Vec<u64> = Vec::new();
    // Warmup
    for _ in 0..50 {
        for &s in inputs {
            let mut e = Engine::new();
            for k in s.chars() {
                let a = match k {
                    '<' => e.backspace(),
                    '~' => e.escape(),
                    c => e.press(c),
                };
                black_box(a);
            }
        }
    }
    // Timed
    for _ in 0..reps {
        for &s in inputs {
            let mut e = Engine::new();
            for k in s.chars() {
                let t0 = Instant::now();
                let a = match k {
                    '<' => e.backspace(),
                    '~' => e.escape(),
                    c => e.press(c),
                };
                let dt = t0.elapsed().as_nanos() as u64;
                black_box(a);
                samples_ns.push(dt);
            }
        }
    }
    samples_ns.sort_unstable();
    let n = samples_ns.len();
    let pct = |p: f64| -> f64 {
        let idx = ((n as f64 * p) as usize).min(n.saturating_sub(1));
        samples_ns[idx] as f64 / 1000.0
    };
    let ge_100us = samples_ns.iter().filter(|&&x| x >= 100_000).count();
    println!(
        "{name:<18} n={n:<6} p50={:6.2}us  p95={:6.2}us  p99={:6.2}us  max={:7.2}us  >=100us={ge_100us}",
        pct(0.50),
        pct(0.95),
        pct(0.99),
        samples_ns[n - 1] as f64 / 1000.0,
    );
}

fn dump_trace() {
    let cases: &[(&str, bool)] = &[
        ("Hoom nay nguowif Vieejt Nam vieets ddoanj code raats muowjt ", false),
        ("Chieeuf thuowr xuwa, khoer khoawns, hoaf nhax, huowu ", false),
        ("cais bug as ", false),
        ("cast as int ", false),
        ("tooi cos ", false),
        ("source code cos ", false),
        ("hafm cos ", false),
        ("dungf Rust ddeer ", false),
        ("ruts tieenf ", false),
        ("rust~ tieenf ", false),
        ("mua 1 list xawng ", false),
        ("taoj 1 list mowis ", false),
        ("mua 2.5 list ", false),
        ("banhs test ", false),
        ("chayj \"test\" ", false),
        ("hafm (cos) ", false),
        ("chaau As ", false),
        ("owr US ", false),
        ("bes us ", false),
        ("is ", false),
        ("create user ", false),
        ("await async ", false),
        ("use< ", false),
        ("as<", false),
        ("cast as<", false),
        ("this~~ a", false),
        ("this~ a", false),
        ("test.rs, ", false),
        ("test.rs) ", false),
        ("anh/chij ", false),
        ("vieetj~s ", false),
        ("trowifiii ", false),
        ("dduwowngf<<cj ", false),
        ("tesst lisst error pass diff off ", false),
        ("@@ ", true),
        ("btw ", true),
        ("dc~ ", true),
    ];
    for &(keys, with_macros) in cases {
        let mut e = Engine::new();
        if with_macros {
            e.set_macros(
                [
                    ("@@".into(), "me@example.com".into()),
                    ("btw".into(), "by the way".into()),
                    ("dc".into(), "được".into()),
                ]
                .into_iter()
                .collect(),
            );
        }
        let mut screen: Vec<char> = Vec::new();
        println!("CASE {keys:?} macros={with_macros}");
        for k in keys.chars() {
            let a = match k {
                '<' => e.backspace(),
                '~' => e.escape(),
                c => e.press(c),
            };
            apply(&mut screen, &a, k);
            println!(
                "  {k:?} => del={} rem={:?} ins={:?} pass={}",
                a.delete, a.removed, a.insert, a.pass
            );
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--dump-trace") {
        dump_trace();
        return;
    }
    println!("=== P0 CHECK: 4 REMOVED RULES & CODA-NG TONE POSITIONS ===");
    for (k, label) in [
        ("dangd ", "late_d off"),
        ("vietej ", "late_hat off"),
        ("vietje ", "late_hat off"),
        ("toio ", "late_hat off"),
        ("luuw ", "late_w off"),
        ("nguoiwf ", "late_w off"),
        ("nguwoif ", "uo_auto off"),
        ("w ", "standalone_w off"),
        ("tw ", "standalone_w off"),
        ("dduwsng ", "coda ng before"),
        ("dduwnsg ", "coda ng inside"),
        ("dduwngs ", "coda ng after"),
    ] {
        println!("  {k:<12} -> {:<12} ({label})", format!("{:?}", replay(k)));
    }

    println!("\n=== P0 BASELINE REPLAY OF 31 SPEC 4.1 VECTORS ===");
    let vectors: &[(&str, &str)] = &[
        ("cais bug as ", "cái bug á "),
        ("cast as int ", "cast as int "),
        ("tooi cos ", "tôi có "),
        ("source code cos ", "source code có "),
        ("hafm cos ", "hàm cos "),
        ("dungf Rust ddeer ", "dùng Rust để "),
        ("ruts tieenf ", "rút tiền "),
        ("rust~ tieenf ", "rút tiền "),
        ("mua 1 list xawng ", "mua 1 lít xăng "),
        ("taoj 1 list mowis ", "tạo 1 list mới "),
        ("mua 2.5 list ", "mua 2.5 lít "),
        ("mua mootj list ", "mua một lít "),
        ("taoj mootj list ", "tạo một list "),
        ("banhs test ", "bánh tét "),
        ("chayj \"test\" ", "chạy \"test\" "),
        ("hafm (cos) ", "hàm (cos) "),
        ("chaau As ", "châu Á "),
        ("owr US ", "ở US "),
        ("bes us ", "bé ú "),
        ("is ", "is "),
        ("create user ", "create user "),
        ("await async ", "await async "),
        ("use< ", "us "),
        ("as<", ""),
        ("cast as<", "cast a"),
        ("this~~ a", "thí a"),
        ("this~ a", "this a"),
        ("test.rs, ", "test.rs, "),
        ("test.rs) ", "test.rs) "),
        ("anh/chij ", "anh/chị "),
        ("vieetj~s ", "vieetjs "),
    ];
    let mut pass = 0usize;
    let mut fail = 0usize;
    for (keys, want) in vectors {
        let got = replay(keys);
        if got == *want {
            pass += 1;
        } else {
            fail += 1;
            println!("  DIFF  {keys:<22} got={got:?}  want={want:?}");
        }
    }
    println!("Spec 4.1 baseline: {pass} match / {fail} diff (expected before P1-P4)");

    println!("\n=== P0 CORE LATENCY BENCHMARK (release, warm) ===");
    bench_group(
        "normal_vi",
        &[
            "Hoom nay nguowif Vieejt Nam vieets ddoanj code raats muowjt maf vaf oonr ddinhj ",
            "Chieeuf thuowr xuwa anh aays giuwx ginf quyeets taam khoer khoawns hoaf nhax ",
        ],
        300,
    );
    bench_group(
        "collision",
        &[
            "as is us this list test rust cos low host docs now mix cost cast max ",
            "cais bug as cast as int hafm cos taoj 1 list mowis dungf Rust ddeer ",
        ],
        400,
    );
    bench_group(
        "editing_bs_esc",
        &[
            "vieetj<<etj tieengs<g nguowif<s this~ cast as< use< ",
            "dduwowngf<<cj thuwowngf<<cs as< ",
        ],
        600,
    );
    bench_group(
        "long_tokens",
        &[
            "user_access_token_refresh_handler_v2 https://hermes.core47.xyz/api/v1/orders ",
            "getUserAccountBalanceByTimestampInMilliseconds ",
        ],
        300,
    );
}
