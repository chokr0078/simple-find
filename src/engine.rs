//! 문서를 찾아 본문을 모으고, 바뀐 파일을 따라간다. 뒤에서 혼자 돌고 화면에는 알리기만 한다.

use crate::extract::{self, Why};
use crate::store::{under, Snap, Store};
use rayon::prelude::*;
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Ioctl::*;
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl};
use windows_sys::Win32::System::Threading::*;

/// 찾을 곳. `roots` 의 폴더 안에서 `skips` 를 뺀다.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Plan { pub roots: Vec<String>, pub skips: Vec<String> }

/// 이름이 이런 폴더는 어디에 있든 보지 않는다. 프로그램이 쓰는 폴더라 사람이 쓴 문서가 없다.
const NEVER: [&str; 10] = ["$recycle.bin", "system volume information", "node_modules", ".git", "__pycache__", "site-packages", ".venv", "$windows.~bt", "windows.old", "$winreagent"];

impl Plan {
    /// 드라이브 바로 아래의 윈도·프로그램 폴더와 사용자의 AppData. 그 안의 폴더를 직접 고르면 본다.
    fn system(low: &str) -> bool {
        let Some(rest) = low.get(3..) else { return false };
        ["windows", "program files", "program files (x86)", "programdata", "perflogs", "recovery"].iter().any(|s| under(rest, s))
            || rest.starts_with("users\\") && rest.split('\\').nth(2) == Some("appdata")
    }
    fn root(&self, low: &str) -> Option<String> { self.roots.iter().map(|r| r.to_lowercase()).filter(|r| under(low, r)).max_by_key(|r| r.len()) }
    /// 이 폴더나 파일을 보는가.
    pub fn has(&self, low: &str) -> bool {
        let Some(r) = self.root(low) else { return false };
        if self.skips.iter().any(|s| under(low, &s.to_lowercase())) { return false }
        let r = r.trim_end_matches('\\');
        if Plan::system(low) && !Plan::system(r) { return false }
        !low[r.len()..].split('\\').any(|p| NEVER.contains(&p))
    }
}

#[derive(Clone, Default, Debug)]
pub struct Progress { pub busy: bool, pub looking: bool, pub done: usize, pub all: usize, pub bytes: u64, pub error: Option<String>, pub rounds: u64 }

#[derive(Default)]
struct Jobs { plan: Option<Plan>, dirty: HashSet<PathBuf>, full: bool, last: Option<Instant> }

pub struct Shared {
    snap: Mutex<Arc<Snap>>,
    progress: Mutex<Progress>,
    jobs: Mutex<Jobs>,
    wake: Condvar,
    stop: AtomicBool,
    /// 찾을 곳이 바뀐 차례. 모으다가 이 수가 달라지면 새로 시작한다.
    turn: AtomicU64,
    notify: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// 시험할 때만 — 닫는 단계마다 시각(밀리초)을 남긴다.
pub fn mark(what: &str) {
    let Some(f) = std::env::var_os("SIMPLE_FIND_CLOSE") else { return };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = std::io::Write::write_all(&mut f, format!("{what} {ms}\n").as_bytes()); }
}

pub struct Engine { pub shared: Arc<Shared>, worker: Option<std::thread::JoinHandle<()>> }

impl Engine {
    pub fn start(dir: PathBuf, notify: Box<dyn Fn() + Send + Sync>) -> Engine {
        let shared = Arc::new(Shared { snap: Default::default(), progress: Default::default(), jobs: Default::default(), wake: Condvar::new(), stop: AtomicBool::new(false), turn: AtomicU64::new(0), notify });
        let s = shared.clone();
        let worker = std::thread::spawn(move || {
            if let Err(e) = work(&s, &dir) { let mut p = lock(&s.progress); p.busy = false; p.error = Some(e.to_string()); std::mem::drop(p); (s.notify)() }
        });
        Engine { shared, worker: Some(worker) }
    }
    pub fn snap(&self) -> Arc<Snap> { lock(&self.shared.snap).clone() }
    pub fn progress(&self) -> Progress { lock(&self.shared.progress).clone() }
    pub fn plan(&self, p: Plan) {
        lock(&self.shared.jobs).plan = Some(p);
        self.shared.turn.fetch_add(1, SeqCst);
        self.shared.wake.notify_all();
    }
    /// 처음부터 끝까지 다시 살핀다. 바뀐 파일만 다시 읽는다.
    pub fn again(&self) { lock(&self.shared.jobs).full = true; self.shared.wake.notify_all() }
    pub fn close(&mut self) {
        // 잠금을 쥐고 켠다. 그러지 않으면 일꾼이 막 잠들려던 때와 겹쳐 신호를 놓치고, 1분 동안 꺼지지 않는다.
        { let _j = lock(&self.shared.jobs); self.shared.stop.store(true, SeqCst); }
        self.shared.wake.notify_all();
        hurry();
        mark("잠금");
        crate::pdf::halt();
        mark("PDF");
        if let Some(w) = self.worker.take() { let _ = w.join(); }
    }
}

struct Found { path: String, low: String, size: u64, time: u64, kind: usize }

/// 클라우드에만 있는 파일은 읽으면 내려받게 되므로 건드리지 않는다.
const CLOUD: u32 = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

fn found(p: &Path, m: &std::fs::Metadata) -> Option<Found> {
    let kind = extract::kind(&p.file_name()?.to_string_lossy())?;
    if m.file_attributes() & CLOUD != 0 || m.len() == 0 { return None }
    let path = p.to_str()?.to_string();
    Some(Found { low: path.to_lowercase(), path, size: m.len(), time: m.last_write_time(), kind })
}

struct Walk<'a> { plan: &'a Plan, halt: &'a (dyn Fn() -> bool + Sync), out: Mutex<Vec<Found>>, unread: Mutex<Vec<String>>, seen: AtomicUsize }

impl Walk<'_> {
    fn go<'s>(&'s self, s: &rayon::Scope<'s>, dir: PathBuf) {
        if (self.halt)() { return }
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            // 없어진 폴더가 아니라 열지 못한 폴더면, 그 안의 문서를 지워진 것으로 보지 않는다.
            Err(e) => { if e.kind() != std::io::ErrorKind::NotFound { lock(&self.unread).push(dir.to_string_lossy().to_lowercase()) } return }
        };
        let mut mine = Vec::new();
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() { continue } // 연결된 폴더는 원래 있는 곳에서 본다
            self.seen.fetch_add(1, Relaxed);
            if t.is_dir() {
                let p = e.path();
                if self.plan.has(&p.to_string_lossy().to_lowercase()) { s.spawn(move |s| self.go(s, p)) }
            } else if extract::kind(&e.file_name().to_string_lossy()).is_some() {
                if let Some(f) = e.metadata().ok().and_then(|m| found(&e.path(), &m)) { mine.push(f) }
            }
        }
        if !mine.is_empty() { lock(&self.out).extend(mine) }
    }
}

/// 우선순위를 낮춘 스레드의 핸들. 닫을 때 되돌린다.
static SLOW: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// 다른 프로그램이 CPU 를 다 쓰고 있으면 우선순위가 낮은 스레드는 몇 초씩 차례를 얻지 못한다. 닫을 때는 기다리는 사람이 있으므로 되돌린다.
fn hurry() { for h in lock(&SLOW).iter() { unsafe { SetThreadPriority(*h as HANDLE, THREAD_PRIORITY_NORMAL); } } }

fn pool(n: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new().num_threads(n).start_handler(|_| unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let h = OpenThread(THREAD_SET_INFORMATION, 0, GetCurrentThreadId());
        if !h.is_null() { lock(&SLOW).push(h as usize) }
    }).build().expect("일꾼을 만들지 못함")
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// 드라이브에 속성을 묻는다. 관리자 권한은 필요 없다. 디스크가 없는 가상 드라이브는 답하지 않는다.
fn ask(root: &str, id: STORAGE_PROPERTY_ID) -> Option<[u8; 1024]> {
    let d = root.get(..2).filter(|d| d.ends_with(':'))?;
    unsafe {
        let h = CreateFileW(wide(&format!(r"\\.\{d}")).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE { return None }
        let q = STORAGE_PROPERTY_QUERY { PropertyId: id, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
        let (mut b, mut n) = ([0u8; 1024], 0);
        let ok = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q as *const _ as _, size_of_val(&q) as u32, b.as_mut_ptr() as _, 1024, &mut n, std::ptr::null_mut());
        CloseHandle(h);
        (ok != 0).then_some(b)
    }
}

/// 회전하는 하드디스크인가. 여러 곳을 한꺼번에 읽으면 오히려 느려진다. 모르면(네트워크·가상 드라이브) 그렇다고 본다.
pub fn spins(root: &str) -> bool { ask(root, StorageDeviceSeekPenaltyProperty).is_none_or(|b| b[8] != 0) }

/// 구글 드라이브처럼 디스크 없이 프로그램이 만들어 보여 주는 드라이브(가상 드라이브와 subst 도 든다). 클라우드면 읽을 때 파일을 내려받는다.
pub fn cloud(root: &str) -> bool { ask(root, StorageDeviceProperty).is_none() }

/// 드라이브에 붙인 이름.
pub fn label(root: &str) -> String {
    let mut b = [0u16; 64];
    unsafe { GetVolumeInformationW(wide(root).as_ptr(), b.as_mut_ptr(), 64, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) };
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)])
}

struct Pools { many: rayon::ThreadPool, few: rayon::ThreadPool }
impl Pools { fn of(&self, root: &str) -> &rayon::ThreadPool { if spins(root) { &self.few } else { &self.many } } }

/// 읽지 못하면 이유를, 다른 프로그램이 잠갔으면 `None`(잠시 뒤 다시).
fn read(f: &Found) -> Option<(String, Why)> {
    if extract::too_big(f.kind, f.size) { return Some((String::new(), Why::Big)) }
    match std::fs::read(&f.path) {
        Ok(b) => Some(extract::read(f.kind, b)),
        Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => None,
        Err(_) => Some((String::new(), Why::Denied)),
    }
}

struct Worker<'a> { s: &'a Shared, store: Store, pools: Pools, saved: Instant, shown: Instant, dirty: bool }

impl Worker<'_> {
    fn publish(&mut self) -> std::io::Result<()> {
        let snap = Arc::new(self.store.snap()?);
        *lock(&self.s.snap) = snap;
        let mut p = lock(&self.s.progress);
        p.bytes = self.store.bytes();
        p.rounds += 1;
        drop(p);
        self.shown = Instant::now();
        (self.s.notify)();
        Ok(())
    }

    /// 새 문서를 읽어 넣는다. 도중에 그만두라고 하면 거기까지 남긴다.
    fn take(&mut self, pool_root: &str, list: &[&Found], halt: &(dyn Fn() -> bool + Sync), count: bool) -> std::io::Result<()> {
        let mut rest = list;
        while !rest.is_empty() && !halt() {
            // 한 번에 읽을 양을 정해 메모리를 아낀다.
            let (mut n, mut sum) = (0, 0u64);
            while n < rest.len() && n < 1024 && (n == 0 || sum + rest[n].size < 256 << 20) { sum += rest[n].size; n += 1 }
            let (now, later) = rest.split_at(n);
            rest = later;
            let got: Vec<_> = self.pools.of(pool_root).install(|| now.par_iter().with_max_len(1).map(|f| {
                if halt() { return None }
                let r = read(f);
                // 창을 닫느라 끊긴 것은 다음에 다시 읽는다.
                if halt() && r.as_ref().is_some_and(|r| r.1 == Why::Stuck) { return None }
                if count { lock(&self.s.progress).done += 1 }
                Some(r)
            }).collect());
            for (f, r) in now.iter().zip(got) {
                match r {
                    Some(Some(r)) => { self.store.put(f.path.clone(), f.size, f.time, r); self.dirty = true }
                    Some(None) => { lock(&self.s.jobs).dirty.insert(f.path.clone().into()); }
                    None => {}
                }
            }
            if self.store.waiting() > 32 << 20 || self.shown.elapsed() > Duration::from_millis(1500) { self.publish()? } else { (self.s.notify)() }
            if self.saved.elapsed() > Duration::from_secs(60) { self.store.save()?; self.saved = Instant::now() }
        }
        crate::pdf::rest();
        Ok(())
    }

    fn full(&mut self, plan: &Plan) -> std::io::Result<()> {
        let turn = self.s.turn.load(SeqCst);
        let s = self.s;
        let halt = move || s.stop.load(Relaxed) || s.turn.load(Relaxed) != turn;
        // 뺀 곳의 본문은 살피기 전에 먼저 버리고, 파일에서도 바로 지운다.
        let out: Vec<String> = self.store.docs.keys().filter(|k| !plan.has(k)).cloned().collect();
        if !out.is_empty() { self.store.owe(); for k in &out { self.store.drop(k); } self.dirty = true; self.publish()? }
        { let mut p = lock(&s.progress); *p = Progress { busy: true, looking: true, bytes: p.bytes, rounds: p.rounds, ..Default::default() } }
        (s.notify)();
        // 디스크가 꽉 차서 다시 쓰지 못하면 다음에 살필 때 다시 해 본다.
        if self.store.owed && matches!(self.store.squeeze(&halt), Ok(true)) { self.publish()?; self.store.sweep() }
        let mut todo: Vec<(String, Vec<Found>)> = Vec::new();
        let mut roots = plan.roots.clone();
        roots.sort_by_key(|r| r.len());
        for r in &roots {
            let low = r.to_lowercase();
            if roots.iter().any(|o| o.len() < r.len() && under(&low, &o.to_lowercase())) && !Plan::system(&low) { continue } // 이미 다른 곳에 들어 있다
            if !Path::new(r).is_dir() { continue }
            let w = Walk { plan, halt: &halt, out: Default::default(), unread: Default::default(), seen: Default::default() };
            self.pools.of(r).scope(|s| w.go(s, r.into()));
            if halt() { return Ok(()) }
            let (list, unread) = (w.out.into_inner().unwrap_or_default(), w.unread.into_inner().unwrap_or_default());
            let here: HashSet<&str> = list.iter().map(|f| f.low.as_str()).collect();
            let gone: Vec<String> = self.store.docs.keys().filter(|k| under(k, &low) && !here.contains(k.as_str()) && !unread.iter().any(|u| under(k, u))).cloned().collect();
            for k in &gone { self.store.drop(k); self.dirty = true }
            let mut new: Vec<Found> = list.into_iter().filter(|f| self.store.docs.get(&f.low).is_none_or(|d| d.size != f.size || d.time != f.time || d.why == Why::Denied)).collect();
            new.sort_unstable_by(|a, b| a.low.cmp(&b.low));
            lock(&s.progress).all += new.len();
            (s.notify)();
            todo.push((r.clone(), new));
        }
        lock(&s.progress).looking = false;
        // 빠른 디스크부터 읽는다.
        todo.sort_by_key(|(r, _)| spins(r));
        for (r, list) in &todo { self.take(r, &list.iter().collect::<Vec<_>>(), &halt, true)? }
        self.settle(!halt())
    }

    fn settle(&mut self, end: bool) -> std::io::Result<()> {
        if self.dirty {
            self.publish()?;
            if end && self.store.wasteful() { let s = self.s; self.store.squeeze(&|| s.stop.load(Relaxed))?; self.publish()?; self.store.sweep() } else { self.store.save()? }
            self.dirty = false;
            self.saved = Instant::now();
        }
        lock(&self.s.progress).busy = false;
        (self.s.notify)();
        Ok(())
    }

    /// 바뀌었다고 알려 온 것만 살핀다.
    fn some(&mut self, plan: &Plan, paths: HashSet<PathBuf>) -> std::io::Result<()> {
        let turn = self.s.turn.load(SeqCst);
        let s = self.s;
        let halt = move || s.stop.load(Relaxed) || s.turn.load(Relaxed) != turn;
        let mut list = Vec::new();
        for p in paths {
            let low = p.to_string_lossy().to_lowercase();
            if !plan.has(&low) { continue }
            match std::fs::symlink_metadata(&p) {
                Ok(m) if m.is_symlink() => {}
                Ok(m) if m.is_dir() => {
                    let w = Walk { plan, halt: &halt, out: Default::default(), unread: Default::default(), seen: Default::default() };
                    self.pools.few.scope(|s| w.go(s, p));
                    list.extend(w.out.into_inner().unwrap_or_default());
                }
                Ok(m) => match found(&p, &m) { Some(f) => list.push(f), None => self.dirty |= self.store.drop(&low) },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.dirty |= self.store.drop(&low) | (self.store.drop_under(&low) > 0),
                Err(_) => {}
            }
        }
        list.retain(|f| self.store.docs.get(&f.low).is_none_or(|d| d.size != f.size || d.time != f.time || d.path != f.path));
        list.sort_unstable_by(|a, b| a.low.cmp(&b.low));
        list.dedup_by(|a, b| a.low == b.low);
        if let Some(f) = list.first() { let r = f.path.clone(); self.take(&r, &list.iter().collect::<Vec<_>>(), &halt, false)? }
        if self.dirty {
            self.publish()?;
            // 자주 바뀌는 파일 때문에 목록을 끊임없이 다시 쓰지 않는다.
            if self.saved.elapsed() > Duration::from_secs(60) { self.settle(true)? }
        }
        Ok(())
    }
}

fn work(s: &Arc<Shared>, dir: &Path) -> std::io::Result<()> {
    let store = Store::open(dir)?;
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let now = Instant::now();
    let mut w = Worker { s, store, pools: Pools { many: pool((n * 3 / 4).max(2)), few: pool(2) }, saved: now, shown: now, dirty: false };
    w.publish()?;
    let own = dir.to_string_lossy().to_lowercase();
    let mut plan = Plan::default();
    let mut eyes: Vec<Watch> = Vec::new();
    loop {
        let (new, full, dirty);
        {
            let mut j = lock(&s.jobs);
            loop {
                if s.stop.load(SeqCst) { drop(j); mark("일꾼이 봄"); eyes.clear(); mark("지켜보기"); if w.dirty { w.store.save()? } if w.store.old { *lock(&s.snap) = Default::default(); w.store.sweep() } mark("저장"); return Ok(()) }
                // 저장이 끝나기를 잠깐 기다렸다가 한꺼번에 본다.
                let quiet = j.last.is_none_or(|t| t.elapsed() > Duration::from_millis(700));
                if j.plan.is_some() || j.full || !j.dirty.is_empty() && quiet { break }
                if w.store.old { w.store.sweep() }
                let rest = Duration::from_millis(if !j.dirty.is_empty() { 300 } else if w.store.old { 1000 } else { 60_000 });
                j = s.wake.wait_timeout(j, rest).unwrap_or_else(|e| e.into_inner()).0;
                if w.dirty && j.dirty.is_empty() && w.saved.elapsed() > Duration::from_secs(60) { drop(j); w.settle(true)?; j = lock(&s.jobs) }
            }
            new = j.plan.take();
            full = std::mem::take(&mut j.full);
            dirty = std::mem::take(&mut j.dirty);
            // 잠긴 파일이 다시 들어오면 조금 있다가 본다.
            j.last = Some(Instant::now());
        }
        let changed = new.is_some();
        if let Some(mut p) = new {
            p.skips.push(own.clone()); // 모아 둔 것을 다시 모으지 않는다
            plan = p;
            eyes = plan.roots.iter().filter_map(|r| Watch::new(r, s.clone())).collect();
        }
        if changed || full { w.full(&plan)? }
        if !dirty.is_empty() { w.some(&plan, dirty)? }
    }
}

/// 폴더 하나를 지켜본다. 바뀐 파일의 이름만 받고 읽는 것은 일꾼이 한다.
struct Watch { h: usize, end: Arc<AtomicBool>, t: Option<std::thread::JoinHandle<()>> }

impl Watch {
    fn new(root: &str, s: Arc<Shared>) -> Option<Watch> {
        let h = unsafe { CreateFileW(wide(root).as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, std::ptr::null_mut()) };
        if h == INVALID_HANDLE_VALUE { return None }
        let (h, end) = (h as usize, Arc::new(AtomicBool::new(false)));
        let (e, root) = (end.clone(), PathBuf::from(root));
        let t = std::thread::spawn(move || {
            let mut buf = vec![0u32; 16 << 10]; // 64KB
            while !e.load(SeqCst) {
                let mut n = 0;
                let ok = unsafe { ReadDirectoryChangesW(h as HANDLE, buf.as_mut_ptr() as _, 64 << 10, 1, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE, &mut n, std::ptr::null_mut(), None) };
                if e.load(SeqCst) { break }
                if ok == 0 { for _ in 0..50 { if e.load(SeqCst) { return } std::thread::sleep(Duration::from_millis(100)) } if !root.is_dir() { break } continue }
                let mut j = lock(&s.jobs);
                if n == 0 { j.full = true } // 너무 많이 바뀌어 놓쳤다. 처음부터 살핀다
                let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
                let mut p = 0;
                while p + 12 <= b.len() {
                    let num = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                    let (next, act, len) = (num(p), num(p + 4), num(p + 8) as usize);
                    let name: Vec<u16> = b[p + 12..p + 12 + len].chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect();
                    let name = OsString::from_wide(&name);
                    let doc = extract::kind(&Path::new(&name).file_name().unwrap_or_default().to_string_lossy()).is_some();
                    let full = root.join(&name);
                    // 문서가 아니면 폴더가 생기거나 옮겨지거나 없어진 것만 뜻이 있다.
                    if doc || matches!(act, FILE_ACTION_REMOVED | FILE_ACTION_RENAMED_OLD_NAME) || matches!(act, FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME) && full.is_dir() { j.dirty.insert(full); j.last = Some(Instant::now()) }
                    if next == 0 { break }
                    p += next as usize;
                }
                drop(j);
                s.wake.notify_all();
            }
        });
        Some(Watch { h, end, t: Some(t) })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.end.store(true, SeqCst);
        // 기다리는 읽기를 끊는다. 막 다시 기다리기 시작한 때와 겹칠 수 있어 끝날 때까지 되풀이한다.
        while self.t.as_ref().is_some_and(|t| !t.is_finished()) { unsafe { CancelIoEx(self.h as HANDLE, std::ptr::null()) }; std::thread::sleep(Duration::from_millis(5)) }
        if let Some(t) = self.t.take() { let _ = t.join(); }
        unsafe { CloseHandle(self.h as HANDLE) };
    }
}

/// 컴퓨터에 달린 드라이브(하드디스크와 SSD). `C:\` 모양.
pub fn drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask >> i & 1 == 1).map(|i| format!(r"{}:\", (b'A' + i) as char)).filter(|r| unsafe { GetDriveTypeW(wide(r).as_ptr()) } == 3).collect()
}


#[cfg(test)]
mod tests {
    use super::*;
    /// 이 컴퓨터의 드라이브를 어떻게 보는지 — cargo test --release --lib seen -- --ignored --nocapture
    #[test]
    #[ignore]
    fn seen() { for d in drives() { println!("{d} 클라우드 {}", cloud(&d)) } }
    #[test] fn plan() {
        let p = Plan { roots: vec![r"C:\".into(), r"D:\글".into()], skips: vec![r"C:\비밀".into()] };
        for ok in [r"c:\글\가.hwp", r"d:\글\나.hwp", r"c:\비밀글\가.hwp", r"c:\users\a\documents\x.txt"] { assert!(p.has(ok), "{ok}") }
        for no in [r"c:\비밀\가.hwp", r"d:\글자\나.hwp", r"c:\windows\a.txt", r"c:\users\a\appdata\local\x.txt", r"c:\a\node_modules\b.md"] { assert!(!p.has(no), "{no}") }
        assert!(Plan { roots: vec![r"C:\ProgramData\글".into()], skips: vec![] }.has(r"c:\programdata\글\a.txt"));
    }
}
