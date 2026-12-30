//! 모아 둔 본문. `text-<번호>.bin` 에 본문을 이어 붙이고, `docs.bin` 에 문서 목록과 위치를 적는다.
//! 원본이 아니라 언제든 다시 만들 수 있는 사본이다. 조금이라도 맞지 않으면 버리고 새로 모은다.

use crate::extract::Why;
use memmap2::{Mmap, MmapOptions};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 뽑는 방법이 바뀌면 올린다. 다르면 모두 다시 모은다.
const MARK: &[u8; 8] = b"SFIND\x00\x00\x01";
/// 버릴 것이 이만큼 쌓이면 파일을 다시 쓴다.
const WASTE: u64 = 64 << 20;

pub struct Doc { pub path: String, pub low: String, pub size: u64, pub time: u64, pub off: u64, pub len: u32, pub why: Why }

impl Doc {
    pub fn pdf(&self) -> bool { self.low.ends_with(".pdf") }
    pub fn name(&self) -> &str { &self.path[self.path.rfind('\\').map_or(0, |i| i + 1)..] }
    pub fn folder(&self) -> &str { &self.path[..self.path.rfind('\\').unwrap_or(0)] }
}

/// 어느 한 순간의 모습. 찾는 동안 모으는 쪽이 바꾸어도 흔들리지 않는다.
#[derive(Default)]
pub struct Snap { pub docs: Vec<Arc<Doc>>, map: Option<Mmap> }

impl Snap {
    pub fn text(&self, d: &Doc) -> &[u8] { self.map.as_ref().and_then(|m| m.get(d.off as usize..d.off as usize + d.len as usize)).unwrap_or(&[]) }
}

pub struct Store { dir: PathBuf, turn: u32, file: File, end: u64, buf: Vec<u8>, live: u64, pub docs: HashMap<String, Arc<Doc>>,
    /// 찾을 곳에서 뺀 문서의 글이 아직 파일에 남아 있을 수 있다.
    pub owed: bool,
    /// 다시 쓰고 남은 옛 파일이 있다. 보고 있는 화면이 놓아야 지워진다.
    pub old: bool }

fn text_file(dir: &Path, turn: u32) -> PathBuf { dir.join(format!("text-{turn}.bin")) }
fn open(p: &Path) -> io::Result<File> { OpenOptions::new().read(true).write(true).create(true).truncate(false).open(p) }

impl Store {
    pub fn open(dir: &Path) -> io::Result<Store> {
        fs::create_dir_all(dir)?;
        let mut s = match Store::load(dir) { Some(s) => s, None => Store { dir: dir.into(), turn: 1, file: open(&text_file(dir, 1))?, end: 0, buf: vec![], live: 0, docs: HashMap::new(), owed: false, old: false } };
        s.file.set_len(s.end)?;
        s.sweep();
        // 표시가 없으면 뺀 곳의 글을 지우다 말았거나, 바로 지우지 않던 0.1.0 이 쓰던 폴더다.
        s.owed = !s.tidy().exists() && s.end > s.live;
        if !s.owed { s.paid() }
        Ok(s)
    }

    fn tidy(&self) -> PathBuf { self.dir.join("tidy") }
    /// 뺀 곳의 글을 지워야 한다고 적어 둔다. 지우기 전에 꺼지면 다음에 켤 때 지운다.
    pub fn owe(&mut self) { self.owed = true; let _ = fs::remove_file(self.tidy()); }
    fn paid(&mut self) { self.owed = false; let _ = fs::write(self.tidy(), b""); }

    /// 옛 파일을 치운다. 이 폴더에는 우리가 만든 것만 있다.
    pub fn sweep(&mut self) {
        self.old = false;
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("text-") && n.ends_with(".bin") && e.path() != text_file(&self.dir, self.turn) && fs::remove_file(e.path()).is_err() { self.old = true }
        }
    }

    fn load(dir: &Path) -> Option<Store> {
        let b = fs::read(dir.join("docs.bin")).ok()?;
        let (body, sum) = b.split_at_checked(b.len().checked_sub(4)?)?;
        if crc32fast::hash(body).to_le_bytes() != sum || body.get(..8)? != MARK { return None }
        let mut p = 8;
        let mut take = |n: usize| { let r = body.get(p..p + n)?; p += n; Some(r) };
        macro_rules! num { ($t:ty) => { <$t>::from_le_bytes(take(std::mem::size_of::<$t>())?.try_into().ok()?) } }
        let (turn, end, count) = (num!(u32), num!(u64), num!(u32));
        let mut docs = HashMap::with_capacity(count as usize);
        let mut live = 0;
        for _ in 0..count {
            let (size, time, off, len, why, n) = (num!(u64), num!(u64), num!(u64), num!(u32), num!(u8), num!(u32));
            let path = std::str::from_utf8(take(n as usize)?).ok()?.to_string();
            if off + len as u64 > end { return None }
            live += len as u64;
            let low = path.to_lowercase();
            docs.insert(low.clone(), Arc::new(Doc { path, low, size, time, off, len, why: Why::from(why) }));
        }
        let file = OpenOptions::new().read(true).write(true).open(text_file(dir, turn)).ok()?;
        if file.metadata().ok()?.len() < end { return None }
        Some(Store { dir: dir.into(), turn, file, end, buf: vec![], live, docs, owed: false, old: false })
    }

    pub fn put(&mut self, path: String, size: u64, time: u64, (s, why): (String, Why)) {
        let low = path.to_lowercase();
        self.drop(&low);
        let off = self.end + self.buf.len() as u64;
        self.buf.extend(s.as_bytes());
        self.live += s.len() as u64;
        self.docs.insert(low.clone(), Arc::new(Doc { path, low, size, time, off, len: s.len() as u32, why }));
    }

    pub fn drop(&mut self, low: &str) -> bool { match self.docs.remove(low) { Some(d) => { self.live -= d.len as u64; true } None => false } }

    /// 폴더째 지운다. `low` 는 끝에 `\` 가 없는 소문자 경로.
    pub fn drop_under(&mut self, low: &str) -> usize {
        let gone: Vec<String> = self.docs.keys().filter(|k| under(k, low)).cloned().collect();
        gone.iter().filter(|k| self.drop(k)).count()
    }

    pub fn waiting(&self) -> usize { self.buf.len() }

    fn flush(&mut self) -> io::Result<()> {
        if self.buf.is_empty() { return Ok(()) }
        self.file.seek(SeekFrom::Start(self.end))?;
        self.file.write_all(&self.buf)?;
        self.end += self.buf.len() as u64;
        self.buf = Vec::new();
        Ok(())
    }

    /// 지금까지 모은 것을 찾을 수 있게 내놓는다.
    pub fn snap(&mut self) -> io::Result<Snap> {
        self.flush()?;
        let mut docs: Vec<Arc<Doc>> = self.docs.values().cloned().collect();
        docs.sort_unstable_by_key(|d| d.off);
        // 길이를 정해 여므로 뒤에 이어 붙여도 이 모습은 그대로다.
        let map = if self.end > 0 { Some(unsafe { MmapOptions::new().len(self.end as usize).map(&self.file)? }) } else { None };
        Ok(Snap { docs, map })
    }

    /// 본문을 먼저 디스크에 적고 목록을 바꿔 넣는다. 도중에 꺼져도 앞의 목록이 맞는다.
    pub fn save(&mut self) -> io::Result<()> {
        self.flush()?;
        self.file.sync_data()?;
        let mut b = MARK.to_vec();
        b.extend(self.turn.to_le_bytes());
        b.extend(self.end.to_le_bytes());
        b.extend((self.docs.len() as u32).to_le_bytes());
        for d in self.docs.values() {
            for n in [d.size, d.time, d.off] { b.extend(n.to_le_bytes()) }
            b.extend(d.len.to_le_bytes());
            b.push(d.why as u8);
            b.extend((d.path.len() as u32).to_le_bytes());
            b.extend(d.path.as_bytes());
        }
        b.extend(crc32fast::hash(&b).to_le_bytes());
        let tmp = self.dir.join("docs.new");
        let mut f = File::create(&tmp)?;
        f.write_all(&b)?;
        f.sync_all()?;
        std::mem::drop(f);
        fs::rename(tmp, self.dir.join("docs.bin"))
    }

    pub fn wasteful(&self) -> bool { let all = self.end + self.buf.len() as u64; all - self.live > WASTE.max(all / 3) }

    /// 버린 본문을 빼고 새 파일에 다시 쓴다. 옛 파일은 보고 있는 화면이 놓은 뒤에 [`Store::sweep`] 이 치운다. 그만두라고 하면 앞의 것을 그대로 둔다.
    pub fn squeeze(&mut self, halt: &dyn Fn() -> bool) -> io::Result<bool> {
        let old = self.snap()?;
        let turn = self.turn + 1;
        let r = self.rewrite(&old, turn, halt);
        if !matches!(r, Ok(true)) { let _ = fs::remove_file(text_file(&self.dir, turn)); return r }
        self.save()?;
        self.paid();
        self.old = true;
        Ok(true)
    }

    fn rewrite(&mut self, old: &Snap, turn: u32, halt: &dyn Fn() -> bool) -> io::Result<bool> {
        let file = open(&text_file(&self.dir, turn))?;
        file.set_len(0)?;
        let mut w = io::BufWriter::with_capacity(1 << 20, file);
        let (mut end, mut docs) = (0u64, HashMap::with_capacity(old.docs.len()));
        for d in &old.docs {
            if halt() { return Ok(false) }
            w.write_all(old.text(d))?;
            docs.insert(d.low.clone(), Arc::new(Doc { path: d.path.clone(), low: d.low.clone(), off: end, ..**d }));
            end += d.len as u64;
        }
        self.file = w.into_inner().map_err(|e| e.into_error())?;
        (self.turn, self.end, self.live, self.docs) = (turn, end, end, docs);
        Ok(true)
    }

    pub fn bytes(&self) -> u64 { self.end + self.buf.len() as u64 }
}

/// `path` 가 `dir` 자신이거나 그 안인가. 둘 다 소문자, `dir` 끝의 `\` 는 있어도 없어도 된다.
pub fn under(path: &str, dir: &str) -> bool {
    let d = dir.trim_end_matches('\\');
    path.strip_prefix(d).is_some_and(|r| r.is_empty() || r.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(s: &mut Store, p: &str, t: &str) { s.put(p.into(), 1, 1, (t.into(), Why::Ok)) }
    fn holds(d: &Path, t: &str) -> bool { fs::read_dir(d).unwrap().flatten().any(|e| fs::read(e.path()).unwrap().windows(t.len()).any(|w| w == t.as_bytes())) }

    /// 찾을 곳에서 뺀 문서의 글은 파일에도 남지 않는다.
    #[test] fn erased() {
        let d = std::env::temp_dir().join(format!("simple-find-store-{}", std::process::id()));
        let mut s = Store::open(&d).unwrap();
        assert!(!s.owed);
        put(&mut s, r"C:\가.txt", "남길 글"); put(&mut s, r"D:\나.txt", "뺀 곳의 글");
        s.save().unwrap();
        let seen = s.snap().unwrap(); // 화면이 보고 있는 것
        s.owe();
        assert_eq!(s.drop_under(r"d:"), 1);
        assert!(!s.squeeze(&|| true).unwrap() && s.owed && holds(&d, "뺀 곳의 글")); // 그만두면 그대로
        std::mem::drop(s);
        let mut s = Store::open(&d).unwrap(); // 지우기 전에 꺼졌으면 목록에 다시 나오고, 엔진이 다시 뺀다
        assert_eq!(s.docs.len(), 2);
        s.owe(); s.drop_under(r"d:");
        assert!(s.squeeze(&|| false).unwrap() && !s.owed);
        s.sweep();
        println!("옛 파일이 남음 {}", s.old);
        assert!(seen.docs.iter().any(|x| seen.text(x) == "뺀 곳의 글".as_bytes())); // 옛 파일을 지웠든 못 지웠든 보고 있던 것은 그대로다
        std::mem::drop(seen);
        s.sweep();
        assert!(!s.old && !holds(&d, "뺀 곳의 글") && holds(&d, "남길 글"));
        let k = s.snap().unwrap(); assert_eq!(k.text(&k.docs[0]), "남길 글".as_bytes()); std::mem::drop((k, s));
        // 0.1.0 이 쓰던 폴더에는 표시가 없다. 버린 글이 있으면 한 번 지운다
        let mut s = Store::open(&d).unwrap(); s.drop(r"c:\가.txt"); s.save().unwrap(); fs::remove_file(s.tidy()).unwrap(); std::mem::drop(s);
        let mut s = Store::open(&d).unwrap(); assert!(s.owed); assert!(s.squeeze(&|| false).unwrap()); s.sweep(); assert!(!holds(&d, "남길 글")); std::mem::drop(s);
        assert!(!Store::open(&d).unwrap().owed);
        for e in fs::read_dir(&d).unwrap().flatten() { fs::remove_file(e.path()).unwrap() } fs::remove_dir(&d).unwrap();
    }
}
