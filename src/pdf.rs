//! PDF 의 글을 읽는다. 구글 크롬이 쓰는 PDFium(`pdfium.dll`)이 실행 파일 옆에 있을 때만 켜진다 — 있으면 「프로」, 없으면 「베이직」.
//! 깨진 PDF 가 창까지 멈추게 하지 않도록, 이 프로그램을 `--read-pdf` 로 하나 더 띄워 그쪽에서 읽는다.

use crate::extract::Why;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::{GetProcessTimes, BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// 검사한 `pdfium.dll` 의 SHA-256. 다른 파일이 그 이름으로 놓여 있으면 읽어 들이지 않는다.
const SUM: &str = "1e87882fd4e480fc1ced12d6fb5c1b39f0d920f00a228832422cc8bbc128cb8f";
/// 한꺼번에 띄우는 수. 하나가 메모리를 수십 MB 쓴다.
const MANY: usize = 6;
/// 파일 하나에 CPU 를 이만큼 쓰고도 끝나지 않거나, 이만큼 전혀 쓰지 못하면 멈춘 것으로 본다.
/// 걸린 시간으로 재지 않는다 — 컴퓨터가 바쁘면 멀쩡한 파일도 몇 분이 걸린다.
const WORK: u64 = 90;
const STILL: u32 = 180;

/// 지금까지 쓴 CPU 시간(0.1마이크로초).
fn cpu(h: HANDLE) -> u64 {
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
    let [a, b, c, d] = &mut t;
    unsafe { GetProcessTimes(h, a, b, c, d) };
    let n = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    n(&t[2]) + n(&t[3])
}

static ON: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
pub fn on() -> bool { ON.load(SeqCst) }

fn dll() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.join("pdfium.dll");
    let b = std::fs::read(&p).ok()?;
    let mut h = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, b.as_ptr(), b.len() as u32, h.as_mut_ptr(), 32) } == 0;
    (ok && h.iter().map(|x| format!("{x:02x}")).collect::<String>() == SUM).then_some(p)
}

/// 프로그램이 켜질 때 맨 먼저 부른다. PDF 를 읽으라고 띄운 것이면 그 일만 하고 끝낸다.
pub fn start() {
    if std::env::args().nth(1).as_deref() == Some("--read-pdf") { serve(); std::process::exit(0) }
    ON.store(dll().is_some(), SeqCst);
}

// ── 부탁하는 쪽 ──

struct Helper { child: Child, job: usize }
impl Drop for Helper { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); unsafe { CloseHandle(self.job as HANDLE) }; } }

#[derive(Default)]
struct Crew { idle: Vec<Helper>, busy: usize, jobs: Vec<usize> }
static CREW: Mutex<Crew> = Mutex::new(Crew { idle: Vec::new(), busy: 0, jobs: Vec::new() });
static FREE: Condvar = Condvar::new();
fn crew() -> MutexGuard<'static, Crew> { CREW.lock().unwrap_or_else(|e| e.into_inner()) }

fn hire() -> Option<Helper> {
    let mut child = Command::new(std::env::current_exe().ok()?).arg("--read-pdf").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).spawn().ok()?;
    unsafe {
        // 창이 꺼지면 함께 꺼지고, 다른 프로그램을 띄우지 못하고, 메모리를 2GB 넘게 쓰지 못한다.
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        i.BasicLimitInformation.ActiveProcessLimit = 1;
        i.ProcessMemoryLimit = 2 << 30;
        let ok = !job.is_null() && SetInformationJobObject(job, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32) != 0 && AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) != 0;
        if !ok { let _ = child.kill(); let _ = child.wait(); CloseHandle(job); return None }
        Some(Helper { child, job: job as usize })
    }
}

fn talk(h: &mut Helper, b: &[u8]) -> std::io::Result<(String, Why)> {
    let i = h.child.stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
    i.write_all(&(b.len() as u64).to_le_bytes())?;
    i.write_all(b)?;
    i.flush()?;
    let o = h.child.stdout.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let mut head = [0u8; 9];
    o.read_exact(&mut head)?;
    let mut s = vec![0; u64::from_le_bytes(head[1..].try_into().unwrap()) as usize];
    o.read_exact(&mut s)?;
    Ok((String::from_utf8_lossy(&s).into_owned(), Why::from(head[0])))
}

/// 읽은 글(다듬기 전)과 형편. 읽다가 멈추거나 꺼지면 그 파일만 건너뛴다.
pub fn read(b: &[u8]) -> (String, Why) {
    let mut c = crew();
    while c.busy >= MANY { c = FREE.wait(c).unwrap_or_else(|e| e.into_inner()) }
    c.busy += 1;
    let h = c.idle.pop();
    drop(c);
    let r = h.or_else(hire).filter(|_| !QUIT.load(SeqCst)).and_then(|mut h| {
        crew().jobs.push(h.job);
        let (done, wait) = mpsc::channel::<()>();
        let job = h.job;
        let late = Arc::new(AtomicBool::new(false));
        let l = late.clone();
        let p = h.child.as_raw_handle() as usize;
        let dog = std::thread::spawn(move || {
            let first = cpu(p as HANDLE);
            let (mut was, mut still) = (first, 0);
            while wait.recv_timeout(Duration::from_secs(1)) == Err(mpsc::RecvTimeoutError::Timeout) {
                let now = cpu(p as HANDLE);
                still = if now == was { still + 1 } else { 0 };
                was = now;
                if now - first > WORK * 10_000_000 || still > STILL { l.store(true, SeqCst); unsafe { TerminateJobObject(job as HANDLE, 1) }; return }
            }
        });
        let r = talk(&mut h, b);
        drop(done);
        let _ = dog.join();
        let mut c = crew();
        c.jobs.retain(|j| *j != h.job);
        match r { Ok(r) if !late.load(SeqCst) => { c.idle.push(h); Some(r) } _ => { drop(c); None } }
    });
    crew().busy -= 1;
    FREE.notify_one();
    r.unwrap_or((String::new(), Why::Stuck))
}

/// 다 읽었으면 놀고 있는 것을 끈다.
pub fn rest() { let v = std::mem::take(&mut crew().idle); drop(v) }
/// 창을 닫을 때 읽던 것까지 멈춘다.
pub fn halt() { QUIT.store(true, SeqCst); for j in &crew().jobs { unsafe { TerminateJobObject(*j as HANDLE, 1) }; } rest() }

// ── 읽는 쪽 ──

type P = *mut c_void;
struct Lib {
    open: unsafe extern "C" fn(*const u8, usize, *const u8) -> P, shut: unsafe extern "C" fn(P), error: unsafe extern "C" fn() -> u32, pages: unsafe extern "C" fn(P) -> i32,
    page: unsafe extern "C" fn(P, i32) -> P, unpage: unsafe extern "C" fn(P), notes: unsafe extern "C" fn(P) -> i32, flat: unsafe extern "C" fn(P, i32) -> i32,
    text: unsafe extern "C" fn(P) -> P, untext: unsafe extern "C" fn(P), count: unsafe extern "C" fn(P) -> i32, code: unsafe extern "C" fn(P, i32) -> u32,
}

impl Lib {
    fn load() -> Option<Lib> {
        let p: Vec<u16> = dll()?.to_str()?.encode_utf16().chain([0]).collect();
        unsafe {
            let m = LoadLibraryExW(p.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if m.is_null() { return None }
            macro_rules! f { ($n:literal) => { std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(m, concat!($n, "\0").as_ptr())?) } }
            let init: unsafe extern "C" fn() = f!("FPDF_InitLibrary");
            init();
            Some(Lib { open: f!("FPDF_LoadMemDocument64"), shut: f!("FPDF_CloseDocument"), error: f!("FPDF_GetLastError"), pages: f!("FPDF_GetPageCount"), page: f!("FPDF_LoadPage"), unpage: f!("FPDF_ClosePage"),
                notes: f!("FPDFPage_GetAnnotCount"), flat: f!("FPDFPage_Flatten"), text: f!("FPDFText_LoadPage"), untext: f!("FPDFText_ClosePage"), count: f!("FPDFText_CountChars"), code: f!("FPDFText_GetUnicode") })
        }
    }

    fn read(&self, b: &[u8]) -> (String, Why) {
        let (mut s, mut lost, mut all) = (String::new(), 0usize, 0usize);
        unsafe {
            let d = (self.open)(b.as_ptr(), b.len(), std::ptr::null());
            if d.is_null() { return (s, if (self.error)() == 4 { Why::Locked } else { Why::Broken }) }
            for i in 0..(self.pages)(d) {
                let mut p = (self.page)(d, i);
                if p.is_null() { continue }
                // 입력칸과 주석에 적힌 글은 쪽 안으로 합쳐야 나온다. 메모리 안의 사본만 바뀐다.
                if (self.notes)(p) > 0 && (self.flat)(p, 0) == 1 { (self.unpage)(p); p = (self.page)(d, i); if p.is_null() { continue } }
                let t = (self.text)(p);
                if !t.is_null() {
                    let u: Vec<u16> = (0..(self.count)(t)).flat_map(|k| match (self.code)(t, k) {
                        0 => { lost += 1; [32, 0] }
                        2 | 0xFFFE | 0xFFFF => [0, 0], // 2 는 줄 끝에서 낱말을 나눈 붙임표
                        c if c > 0xFFFF => { all += 1; let c = c - 0x10000; [0xD800 + (c >> 10) as u16, 0xDC00 + (c & 1023) as u16] }
                        c => { all += (c > 32) as usize; [c as u16, 0] }
                    }).filter(|c| *c != 0).collect();
                    s.push_str(&String::from_utf16_lossy(&u));
                    s.push('\n');
                    (self.untext)(t);
                }
                (self.unpage)(p);
            }
            (self.shut)(d);
        }
        // 글자를 알아보지 못한 것이 이백에 하나를 넘으면 빠진 글이 더 있기 쉽다.
        (s, if lost * 200 > all + lost { Why::Partial } else { Why::Ok })
    }
}

fn serve() {
    let Some(lib) = Lib::load() else { return };
    let (mut i, mut o) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut n = [0u8; 8];
    while i.read_exact(&mut n).is_ok() {
        let mut b = vec![0; u64::from_le_bytes(n) as usize];
        if i.read_exact(&mut b).is_err() { return }
        let (s, why) = lib.read(&b);
        if o.write_all(&[why as u8]).and_then(|_| o.write_all(&(s.len() as u64).to_le_bytes())).and_then(|_| o.write_all(s.as_bytes())).and_then(|_| o.flush()).is_err() { return }
    }
}
