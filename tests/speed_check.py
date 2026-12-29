"""진짜 원고로 창 프로그램의 속도와 메모리를 잰다. 숫자만 낸다.   hidden_desktop.py … python -X utf8 tests/speed_check.py <모아 둔 폴더> <찾을 폴더>"""
import ctypes, os, pathlib, subprocess, sys, time
from ctypes import wintypes as W
u = ctypes.WinDLL('user32'); u.FindWindowW.restype = u.FindWindowExW.restype = W.HWND; u.FindWindowExW.argtypes = [W.HWND, W.HWND, W.LPCWSTR, W.LPCWSTR]; u.SendMessageW.argtypes = [W.HWND, W.UINT, ctypes.c_size_t, ctypes.c_void_p]; u.PostMessageW.argtypes = [W.HWND, W.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
D = pathlib.Path(sys.argv[1]); (D / 'settings.txt').write_text(f'window=40,40,1500,900,0\nroot={sys.argv[2]}\nlang=ko\n', 'utf8'); X = D / 'state.txt'
def st(cmd=0):
    X.unlink(missing_ok=True); u.SendMessageW(h, 0x8009, cmd, None); x = X.read_text('utf8').split('\n'); return int(x[0]), int(x[1]), x[2] == 'true', float(x[3])
K = ctypes.WinDLL('kernel32'); K.K32GetProcessMemoryInfo.argtypes = [W.HANDLE, ctypes.c_void_p, W.DWORD]
def mem(): b = (ctypes.c_size_t * 11)(); K.K32GetProcessMemoryInfo(int(p._handle), b, 88); return f'혼자 쓰는 메모리 {b[9] >> 20}MB, 올라와 있는 것 모두 {b[2] >> 20}MB'
K.GetSystemTimes.argtypes = [ctypes.c_void_p] * 3; K.GetProcessTimes.argtypes = [W.HANDLE] + [ctypes.c_void_p] * 4
def cpu():
    a, b = [ctypes.c_uint64() for _ in range(3)], [ctypes.c_uint64() for _ in range(4)]; K.GetSystemTimes(*map(ctypes.byref, a)); K.GetProcessTimes(int(p._handle), *map(ctypes.byref, b)); return (a[1].value + a[2].value - a[0].value) / 1e7, (b[2].value + b[3].value) / 1e7
def others(was, sec): now = cpu(); return f'그동안 다른 일이 쓴 CPU {(now[0] - was[0] - now[1] + was[1]) / sec:.1f}코어(PDF 를 읽는 프로세스도 여기에 든다)'
def idle():
    # 다른 일이 스무 코어 가운데 다섯 넘게 쓰면 기다린다
    v = [ctypes.c_uint64() for _ in range(3)]; g = lambda: (K.GetSystemTimes(*map(ctypes.byref, v)), (v[1].value + v[2].value - v[0].value) / 1e7)[1]; a = g(); time.sleep(6); return (g() - a) / 6 < 5
end = time.time() + 900
while not idle():
    if time.time() > end: sys.exit('컴퓨터가 계속 바빠 재지 못함')
t = time.time(); p = subprocess.Popen([os.environ.get('SIMPLE_FIND_EXE') or str(pathlib.Path(__file__).parent.parent / 'target/release/SimpleFind.exe')], env=dict(os.environ, SIMPLE_FIND_DATA=str(D)))
c0 = cpu()
while not (h := u.FindWindowW('SimpleFindWindow', None)): time.sleep(.005)
while st()[1] == 0: time.sleep(.005)
print(f'켜서 찾을 수 있을 때까지 {time.time() - t:.2f}초, 문서 {st()[1]}'); e = u.FindWindowExW(h, None, 'Edit', None)
while st()[2]: time.sleep(.05)
print(f'바뀐 것 살피기까지 {time.time() - t:.2f}초, 문서 {st()[1]} ·', mem(), '·', others(c0, time.time() - t)); c0, t1 = cpu(), time.time()
for w in ['조조', '제갈량', '그는 말했다', '"그는 말했다"', '이', '없을만한낱말쀍', 'chatgpt']:
    u.SendMessageW(e, 12, 0, ctypes.create_unicode_buffer(w)); a = time.time(); time.sleep(.9); s = st(); t2 = time.time(); st(); print(f'「{w}」 문서 {s[0]} {s[3]:.0f}ms')
print('찾은 뒤', mem(), '·', others(c0, time.time() - t1)); u.PostMessageW(h, 0x112, 0xF020, 0); time.sleep(1); print('최소화', mem()); u.PostMessageW(h, 0x112, 0xF120, 0); time.sleep(.5); u.SendMessageW(e, 12, 0, ctypes.create_unicode_buffer('관우')); time.sleep(2); print(f'돌아와 첫 찾기 {st()[3]:.0f}ms'); u.PostMessageW(h, 16, 0, 0); print('끝난 코드', p.wait(15))
