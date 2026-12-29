"""시험용 설정 없이 평소처럼 켜서 본다 — 두 번 켜면 창 하나, 새 버전으로 바꾸면 다시 켜짐, 모아 둔 자료는 그대로. 쓰던 심플찾기를 끄고 보이지 않는 데스크톱에서 한다.
    python <claude-skills>/tools/hidden_desktop/hidden_desktop.py --초 60 python -X utf8 tests/real_run.py <빈 폴더>"""
import ctypes, os, pathlib, shutil, subprocess, sys, time
from ctypes import wintypes as W
R = pathlib.Path(__file__).resolve().parent.parent; sys.path.insert(0, str(R / 'tools')); import make_release as rel, pack
u = ctypes.WinDLL('user32'); H = W.HWND; u.FindWindowExW.restype = u.GetDlgItem.restype = H; u.FindWindowExW.argtypes = [H, H, W.LPCWSTR, W.LPCWSTR]; u.GetDlgItem.argtypes = [H, W.INT]; u.SendMessageW.argtypes = [H, W.UINT, ctypes.c_size_t, ctypes.c_void_p]; u.PostMessageW.argtypes = [H, W.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
T = pathlib.Path(sys.argv[1]).resolve(); A, N, E = T / 'app', T / 'new', T / 'docs'; T.mkdir(); E.mkdir(); (E / 'a.txt').write_text('조조', 'utf8'); shutil.copytree(R / 'dist/심플찾기 프로', A, ignore=shutil.ignore_patterns('SimpleFind-data')); (A / 'SimpleFind-data').mkdir(); (A / 'SimpleFind-data/settings.txt').write_text(f'root={E}\nlang=ko\n', 'utf8')
files = {n: (A / p).read_bytes() for n, p in pack.edition('app.txt')[1].items()}; files['SimpleFind.exe'] += b'\0'; rel.make(N, '9.0.0', '2027-01-03', files); bad = 0
env = {k: v for k, v in os.environ.items() if k != 'SIMPLE_FIND_DATA'} | {'APPKIT_RELEASE': str(N)}; run = lambda: subprocess.Popen([str(A / 'SimpleFind.exe')], env=env)
def until(f, sec=15):
    end = time.time() + sec
    while time.time() < end:
        if v := f(): return v
        time.sleep(.05)
def wins(c='SimpleFindWindow'):
    o, h = [], None
    while h := u.FindWindowExW(None, h, c, None): o.append(h)
    return o
def text(h): b = ctypes.create_unicode_buffer(300); u.SendMessageW(h, 13, 300, b); return b.value
def ok(n, v, more=''):
    global bad; bad += not v; print('통과' if v else '실패', n, '' if v else more)
p = run(); h = until(wins)[0]; ok('하루 한 번 확인이 제목에 나옴', until(lambda: '새 버전 9.0.0' in text(h)), text(h)); q = run(); ok('또 켜면 창은 그대로 하나', q.wait(10) == 0 and len(wins()) == 1, wins())
time.sleep(1); u.PostMessageW(h, 0x111, 107, 0); until(lambda: wins('#32768'), 3); time.sleep(.6)
for v in (0x26, 0x0D): u.PostMessageW(h, 0x100, v, 0); time.sleep(.2)
d = until(lambda: wins('AppKitAbout'), 4); ok('정보 창', bool(d)); u.PostMessageW(u.GetDlgItem(d[0], 601), 0xF5, 0, 0); ok('옛 것이 끝남', until(lambda: p.poll() is not None)); w = until(wins); ok('새 것이 켜짐', bool(w)); time.sleep(1.5)
ok('실행 파일이 바뀜', (A / 'SimpleFind.exe').read_bytes() == files['SimpleFind.exe']); ok('옛 파일을 치움', not list(A.glob('*.old')), list(A.glob('*.old'))); ok('모아 둔 자료와 설정은 그대로', (A / 'SimpleFind-data/docs.bin').exists() and f'root={E}' in (A / 'SimpleFind-data/settings.txt').read_text('utf8'))
def owner(h): x = W.DWORD(); u.GetWindowThreadProcessId(H(h), ctypes.byref(x)); return x.value
for i in range(5):
    u.PostMessageW(w[0], 16, 0, 0); time.sleep(.03 * i); q = run(); w = until(lambda: [h for h in wins() if owner(h) == q.pid and u.IsWindowVisible(H(h))]); ok(f'닫자마자 다시 켜면 새 창 {i + 1}', bool(w), (wins(), q.poll())); time.sleep(.3)
    if not w: sys.exit('새 창이 없음')
u.PostMessageW(w[0], 16, 0, 0); ok('닫힘', until(lambda: not wins())); print('실패', bad); sys.exit(bad > 0)
