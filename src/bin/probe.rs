//! 시험용 — 모으기와 찾기를 창 없이 돌리고 숫자만 낸다. 원고 내용은 출력하지 않는다.
//! `probe <모아 둘 폴더> <찾을 곳>… -- <찾을 말>…`
use simple_find::{engine::*, extract::*, search::*};
use std::{collections::BTreeMap, sync::atomic::AtomicU64, time::{Duration, Instant}};
fn main() {
    simple_find::pdf::start();
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "--드라이브" { for d in drives() { println!("{d} 「{}」 클라우드 {} 회전 {}", label(&d), cloud(&d), spins(&d)) } return }
    if a[0] == "--뽑기" { for l in std::fs::read_to_string(&a[1]).unwrap().lines() { let (p, o) = l.split_once('\t').unwrap(); let (s, w) = read(kind(p).unwrap(), std::fs::read(p).unwrap()); std::fs::write(o, s).unwrap(); std::fs::write(format!("{o}.why"), format!("{w:?}")).unwrap() } return }
    let cut = a.iter().position(|x| x == "--").unwrap_or(a.len());
    let t = Instant::now();
    let mut e = Engine::start(a[0].clone().into(), Box::new(|| {}));
    while e.progress().rounds == 0 { if let Some(x) = e.progress().error { println!("오류 {x}"); return } std::thread::sleep(Duration::from_millis(1)) }
    println!("모아 둔 것 열기 {:.0}ms 문서 {}", t.elapsed().as_secs_f64() * 1e3, e.snap().docs.len());
    let t = Instant::now();
    let r = e.progress().rounds;
    e.plan(Plan { roots: a[1..cut].to_vec(), skips: vec![] });
    std::thread::sleep(Duration::from_millis(50));
    let mut looked = None;
    loop { let p = e.progress(); if !p.looking && looked.is_none() { looked = Some((t.elapsed(), p.all)) } if !p.busy { break } std::thread::sleep(Duration::from_millis(20)) }
    let (s, p) = (e.snap(), e.progress());
    let (lt, n) = looked.unwrap();
    println!("살피기 {:.1}초, 새로 읽을 것 {n}, 모두 {:.1}초, 내놓은 횟수 {}, 문서 {}, 본문 {}MB", lt.as_secs_f64(), t.elapsed().as_secs_f64(), p.rounds - r, s.docs.len(), p.bytes >> 20);
    let mut by: BTreeMap<(&str, String), usize> = BTreeMap::new();
    for d in &s.docs { *by.entry((KINDS[kind(d.name()).unwrap()], format!("{:?}", d.why))).or_default() += 1 }
    println!("{by:?}");
    let now = AtomicU64::new(0);
    for q in &a[(cut + 1).min(a.len())..] {
        let mut v = vec![];
        let mut n = 0;
        for _ in 0..7 { let t = Instant::now(); let r = run(&s, &Query::new(q).unwrap(), &Scope::default(), Order::Best, &now, 0).unwrap(); v.push(t.elapsed().as_secs_f64() * 1e3); n = r.len() }
        let first = v[0]; v.sort_by(f64::total_cmp);
        println!("「{q}」 문서 {n} 처음 {first:.1}ms 가운데값 {:.1}ms", v[3]);
    }
    let t = Instant::now(); e.close(); println!("닫기 {:.0}ms", t.elapsed().as_secs_f64() * 1e3);
}
