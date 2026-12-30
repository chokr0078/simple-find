"""진짜 창 검사. 쓰는 사람의 문서는 쓰지 않고 시험 폴더를 만들어 쓴다.
    python hidden_desktop.py --초 90 python -X utf8 tests/window_check.py [사진 폴더]"""
import atexit, ctypes, os, pathlib, shutil, subprocess, sys, tempfile, time, zipfile
from ctypes import wintypes as W
from PIL import Image
u, g = ctypes.WinDLL('user32'), ctypes.WinDLL('gdi32')
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)); Z, L, V, I, H, B = ctypes.c_size_t, ctypes.c_ssize_t, ctypes.c_void_p, W.INT, W.HWND, W.BOOL
for f, r, a in [(u.FindWindowExW, H, [H, H, W.LPCWSTR, W.LPCWSTR]), (u.SendMessageW, L, [H, W.UINT, Z, V]), (u.PostMessageW, B, [H, W.UINT, Z, L]), (u.GetWindowRect, B, [H, V]), (u.PrintWindow, B, [H, W.HDC, W.UINT]), (u.GetDC, W.HDC, [H]), (u.ReleaseDC, I, [H, W.HDC]),
                (g.CreateCompatibleDC, W.HDC, [W.HDC]), (g.CreateCompatibleBitmap, W.HBITMAP, [W.HDC, I, I]), (g.SelectObject, W.HGDIOBJ, [W.HDC, W.HGDIOBJ]), (g.DeleteObject, B, [W.HGDIOBJ]), (g.DeleteDC, B, [W.HDC]), (g.GetDIBits, I, [W.HDC, W.HBITMAP, W.UINT, W.UINT, V, V, W.UINT]), (u.GetWindowThreadProcessId, W.DWORD, [H, V])]: f.restype, f.argtypes = r, a
R = pathlib.Path(__file__).resolve().parent.parent; EXE = pathlib.Path(os.environ.get('SIMPLE_FIND_EXE') or R / 'target/release/SimpleFind.exe')
SHOT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else None
T = pathlib.Path(tempfile.mkdtemp(prefix='심플찾기 시험 ')); D, N = T / '모은 것', T / '문서'; bad = 0
def ok(name, v, more=''):
    global bad; bad += not v; print('통과' if v else '실패', name, more if not v else '')
def until(f, sec=8):
    end = time.time() + sec
    while time.time() < end:
        if v := f(): return v
        time.sleep(.05)
def win(pid, name):
    h = None
    while h := u.FindWindowExW(None, h, name, None):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid: return h
def shot(h, name):
    if not SHOT: return
    r = W.RECT(); u.GetWindowRect(h, ctypes.byref(r)); w, t = r.right - r.left, r.bottom - r.top
    dc = u.GetDC(None); m = g.CreateCompatibleDC(dc); b = g.CreateCompatibleBitmap(dc, w, t); g.SelectObject(m, b); u.PrintWindow(h, m, 2)
    head = (ctypes.c_int32 * 10)(40, w, -t, 1 | 32 << 16); o = ctypes.create_string_buffer(w * t * 4); g.GetDIBits(m, b, 0, t, o, head, 0)
    Image.frombuffer('RGB', (w, t), o, 'raw', 'BGRX', 0, 1).save(SHOT / f'{name}.png'); g.DeleteObject(b); g.DeleteDC(m); u.ReleaseDC(None, dc)
class App:
    def __init__(s, *lines):
        D.mkdir(exist_ok=True); (D / 'settings.txt').write_text('\n'.join(['window=40,40,1500,900,0', 'lang=ko', *lines]) + '\n', 'utf8')
        s.p = subprocess.Popen([str(EXE)], env=dict(os.environ, SIMPLE_FIND_DATA=str(D), SIMPLE_FIND_CLOSE=str(T / 'close.txt'))); atexit.register(s.p.kill)
        s.h = until(lambda: win(s.p.pid, 'SimpleFindWindow')); s.e = until(lambda: u.FindWindowExW(s.h, None, 'Edit', None)); time.sleep(.4)
    def st(s, cmd=0):
        (D / 'state.txt').unlink(missing_ok=True); u.SendMessageW(s.h, 0x8009, cmd, None); x = until(lambda: (D / 'state.txt').exists() and (D / 'state.txt').read_text('utf8').split('\n'))
        if not x: sys.exit(f'창이 답하지 않음, 끝난 코드 {s.p.poll()} ' + (D / 'panic.txt').read_text('utf8') if (D / 'panic.txt').exists() else f'창이 답하지 않음 {s.p.poll()}')
        return dict(hits=int(x[0]), docs=int(x[1]), busy=x[2] == 'true', ms=float(x[3]), mark=x[4], sel=int(x[5]), scope=x[6], first=x[7].split('\t'))
    def find(s, q): b = ctypes.create_unicode_buffer(q); u.SendMessageW(s.e, 12, 0, b); time.sleep(.3); return s.st()
    def put(s, cmd, file, v): (D / file).write_text(v, 'utf8'); s.st(cmd); time.sleep(.3); return s.st()
    def close(s):
        # 저장을 마치고 자리를 내준 때(「끝냄」)까지를 잰다. 컴퓨터가 바쁘면 그 뒤에 윈도가 프로세스를 걷는 데 더 걸릴 수 있어 「끝」으로 따로 보인다.
        f = T / 'close.txt'; f.write_text('', 'utf8'); t = time.time(); u.PostMessageW(s.h, 16, 0, 0); s.p.wait(40); e = time.time()
        v = {a: int(b) / 1000 - t for a, b in (x.rsplit(' ', 1) for x in f.read_text('utf8').splitlines())}; s.took = ' '.join(f'{a} {b:.2f}' for a, b in v.items()) + f' 끝 {e - t:.2f}'; return v.get('끝냄', 99)
def left(): return EXE.name in subprocess.run(['powershell', '-NoProfile', '-Command', "Get-Process | Where-Object Path -eq '%s' | ForEach-Object { '%s' }" % (EXE, EXE.name)], capture_output=True, text=True).stdout
def make_pdfs(X):
    import pymupdf as M
    d = M.open(); p = d.new_page(); y = 80
    for t in ['조조는 적벽에서 싸웠으나 크', '게 졌다고 적혀 있다.', 'This was writ-', 'ten example here']: p.insert_text((60, y), t, fontname='korea', fontsize=14); y += 20
    d.save(X / '줄.pdf'); d.save(X / '암호.pdf', encryption=M.PDF_ENCRYPT_AES_256, user_pw='x', owner_pw='y')
    d = M.open(); p = d.new_page(); w = M.Widget(); w.field_type = M.PDF_WIDGET_TYPE_TEXT; w.field_name = 'a'; w.rect = M.Rect(50, 50, 400, 90); w.field_value = 'gwando'; p.add_widget(w); a = p.add_freetext_annot(M.Rect(50, 120, 400, 160), '관도대전', fontname='korea'); a.update(); p.insert_text((60, 300), 'form'); d.save(X / '입력칸.pdf')
    d = M.open(); p = d.new_page(); p.draw_rect(M.Rect(50, 50, 200, 200), fill=(0, 0, 0)); d.save(X / '그림뿐.pdf'); (X / '깨짐.pdf').write_bytes(b'%PDF-1.7 broken'); (X / '글.txt').write_text('이 폴더의 글', 'utf8')
def pack(p, files):
    with zipfile.ZipFile(p, 'w', zipfile.ZIP_DEFLATED) as z:
        for n, t in files.items(): z.writestr(n, t)
for d in ('원고/가', '원고/나', '비밀', 'node_modules'): (N / d).mkdir(parents=True)
(N / '원고/가/첫째.txt').write_text('앞 글\n조조는 웃었다. 조조가 말했다.\n' + '가나다라 ' * 9000 + '\n끝에 조조가 섰다', 'utf8')
(N / '원고/가/둘째.md').write_bytes('유비와 조조가 만났다. Word 하나'.encode('cp949'))
(N / '원고/나/계약서 사본.txt').write_text('말이 조조에게 갔다', 'utf-16')
(N / '비밀/숨김.txt').write_text('조조 비밀', 'utf8'); (N / 'node_modules/a.md').write_text('조조', 'utf8')
pack(N / '셋째.docx', {'word/document.xml': '<w:document><w:body><w:p><w:r><w:t>적벽에서 조</w:t></w:r><w:r><w:t>조가 졌다</w:t></w:r></w:p></w:body></w:document>'})
pack(N / '넷째.hwpx', {'Contents/section0.xml': '<hs:sec><hp:p><hp:run><hp:t>관도의 조조</hp:t></hp:run></hp:p></hs:sec>'})
pack(N / '다섯째.xlsx', {'xl/sharedStrings.xml': '<sst><si><t>이름</t></si><si><t>조조</t></si></sst>'}); (N / '깨짐.docx').write_bytes(b'PK\3\4broken')
HWP = os.environ.get('SIMPLE_FIND_HWP')      # 글이 없는 hwp 하나. 없으면 hwp 는 빼고 본다
if HWP: shutil.copy(HWP, N / '빈 판형.hwp')
a = App(f'root={N}', f'skip={N / "비밀"}'); until(lambda: not a.st()['busy'] and a.st()['docs'] > 5)
s = a.st(); ok('문서 수 — 찾지 않을 폴더와 node_modules 는 뺌', s['docs'] == 7 + bool(HWP), s)
s = a.find('조조'); ok('여섯 형식·글자 부호에서 찾음', s['hits'] == 6, s); shot(a.h, '1 찾기')
s = a.find('말 조조'); ok('떨어진 낱말도 찾음', s['hits'] == 2, s)
s = a.find('"말 조조"'); ok('큰따옴표는 그대로만', s['hits'] == 0, s)
s = a.find('word'); ok('대소문자', s['hits'] == 1, s); s = a.find('ㄱㅇㅅ'); ok('이름의 초성', s['hits'] == 1 and '계약서' in s['first'][0], s)
s = a.find('첫째'); ok('이름으로 찾음', s['hits'] == 1 and s['first'][1] == 'Name', s)
a.find('조조'); s = a.put(1, 'scope.txt', str(N / '원고')); ok('폴더를 정해 찾기', s['hits'] == 3, s); s = a.put(1, 'scope.txt', str(N / '원고' / '나')); ok('안쪽 폴더', s['hits'] == 1, s); shot(a.h, '2 폴더 정함')
s = a.put(1, 'scope.txt', ''); ok('다시 전체', s['hits'] == 6, s); s = a.put(2, 'kinds.txt', '1'); ok('한글 형식만', s['hits'] == 1 and s['first'][0].endswith('hwpx'), s); a.put(2, 'kinds.txt', '0')
s = a.put(1, 'scope.txt', str(N / '원고/가')); u.SendMessageW(a.e, 0x100, 0x28, None); s = a.st(); ok('아래 화살표로 다음 문서', s['sel'] == 1 and s['mark'] == '0 3', s); a.st(3); s = a.st(3); ok('멀리 떨어진 다음 찾은 곳', s['mark'] == '2 3', s); time.sleep(.2); shot(a.h, '7 끝 찾은 곳'); a.put(1, 'scope.txt', '')
s = a.st(4); ok('못 읽은 문서 목록', s['hits'] >= 1, s); time.sleep(.2); shot(a.h, '3 못 읽은 문서'); a.st(4)
a.find('조조'); (N / '새 글.txt').write_text('새로 쓴 조조', 'utf8'); ok('새 파일을 따라감', until(lambda: a.st()['hits'] == 7), a.st())
(N / '새 글.txt').write_text('이제 유비만', 'utf8'); ok('고친 파일', until(lambda: a.st()['hits'] == 6), a.st())
(N / '원고/가').rename(N / '원고/옮김'); time.sleep(2.5); s = a.put(1, 'scope.txt', str(N / '원고/옮김')); ok('폴더 이름을 바꿔도 따라감', s['hits'] == 2, s); s = a.put(1, 'scope.txt', ''); ok('옛 이름은 없어짐', s['hits'] == 6, s)
(N / '넷째.hwpx').unlink(); ok('지운 파일', until(lambda: a.st()['hits'] == 5), a.st())
(N / '비밀/또.txt').write_text('조조', 'utf8'); time.sleep(1.5); ok('찾지 않을 폴더는 새 파일도 안 봄', a.st()['hits'] == 5, a.st())
ok('닫기', a.close() < 3, a.took); (N / '꺼진 동안.txt').write_text('조조', 'utf8'); (N / '셋째.docx').unlink()
a = App(f'root={N}', f'skip={N / "비밀"}', 'theme=light'); s = a.find('조조'); ok('꺼진 동안 바뀐 것을 따라잡음', until(lambda: a.st()['hits'] == 5) and not any('셋째' in x for x in a.st()['first']), a.st()); shot(a.h, '4 밝은 화면'); a.close()
PRO = (EXE.parent / 'pdfium.dll').exists(); b = ctypes.create_unicode_buffer(99); X = T / 'PDF'; X.mkdir(); make_pdfs(X)
a = App(f'root={X}'); until(lambda: not a.st()['busy'] and a.st()['docs'] >= (6 if PRO else 1)); time.sleep(.5); u.GetWindowTextW(a.h, b, 99); ok('창 제목', b.value == ('심플찾기 프로' if PRO else '심플찾기 베이직'), b.value); s = a.st(); ok('PDF는 프로에서만 모음', s['docs'] == (6 if PRO else 1), s)
if PRO:
    s = a.find('적벽에서'); ok('PDF의 글', s['hits'] == 1 and s['first'][0].endswith('줄.pdf'), s); s = a.find('크게 졌다고'); ok('줄이 바뀌며 끊긴 말', s['hits'] == 1 and s['mark'] == '0 1', s); time.sleep(.2); shot(a.h, '8 PDF')
    s = a.find('관도대전'); ok('입력칸에 적은 글', s['hits'] == 1 and '입력칸' in s['first'][0], s); s = a.find('WRITTEN example'); ok('영문 대소문자와 줄바꿈', s['hits'] == 1, s)
    s = a.put(2, 'kinds.txt', '6'); ok('PDF 형식만', s['hits'] == 1, s); a.put(2, 'kinds.txt', '0'); s = a.st(4); ok('못 읽은 PDF — 암호·깨짐·그림뿐', s['hits'] == 3, s); time.sleep(.2); shot(a.h, '9 못 읽은 PDF'); a.st(4)
    a.find('적벽에서'); (X / '새것.pdf').write_bytes((X / '줄.pdf').read_bytes()); ok('새 PDF를 따라감', until(lambda: a.st()['hits'] == 2), a.st())
ok('PDF를 읽은 뒤 닫기', a.close() < 3, a.took); ok('남은 프로세스 없음', not left())
b = (D / 'docs.bin').read_bytes(); (D / 'docs.bin').write_bytes(b[:40] + b'\xff' + b[41:]); a = App(f'root={N}', f'skip={N / "비밀"}'); a.find('조조'); ok('모아 둔 목록이 깨지면 새로 모음', until(lambda: a.st()['hits'] == 5), a.st()); a.close()
# 찾을 곳 — 검색창 위의 메뉴 줄. 진짜 드라이브를 누르면 쓰는 사람의 문서를 모으므로 시험 폴더를 빈 드라이브 글자(L)로 연결해 그것만 누른다.
def tops(a):
    h, o = None, []
    while h := u.FindWindowExW(None, h, None, None):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(p)); b = ctypes.create_unicode_buffer(60); u.GetClassNameW(h, b, 60)
        if p.value == a.p.pid and u.IsWindowVisible(h) and not b.value.startswith('UAC'): o.append(b.value)
    return o
def bar(a): a.st(5); return {x[0]: (x[1] == 'true', int(x[2]), int(x[3])) for x in (l.split('\t') for l in (D / 'bar.txt').read_text('utf8').splitlines())}
def item(a, name): return next(((k, *v) for k, v in bar(a).items() if k.startswith(name)), None)
def click(a, name): assert name in (L, '따로 찾을 폴더', '찾지 않을 폴더'); _, _, x, y = item(a, name); u.PostMessageW(a.h, 0x201, 1, y << 16 | x); u.PostMessageW(a.h, 0x202, 0, y << 16 | x); time.sleep(.4)
def answer(a, i): d = until(lambda: win(a.p.pid, '#32770'), 3); d and u.PostMessageW(d, 0x111, i, 0); until(lambda: not win(a.p.pid, '#32770'), 3); return bool(d)
def pickup(a, *keys): until(lambda: '#32768' in tops(a), 3); time.sleep(.5); [(u.PostMessageW(a.h, 0x100, k, 0), time.sleep(.2)) for k in keys]
def saved(k): return [l[len(k) + 1:] for l in (D / 'settings.txt').read_text('utf8').splitlines() if l.startswith(k + '=')]
u.IsWindowVisible.argtypes = [H]; u.GetClassNameW.argtypes = [H, W.LPWSTR, I]; u.SetWindowPos.argtypes = [H, H, I, I, I, I, W.UINT]
DOWN, ENTER = 0x28, 0x0D; L = next(x for x in ('W:', 'V:', 'U:', 'T:', 'S:') if not subprocess.run(['subst', x, str(N)], capture_output=True).returncode); atexit.register(lambda: subprocess.run(['subst', L, '/d'], capture_output=True))
D = T / '새로'; a = App(); ok('처음 켜도 창은 하나', tops(a) == ['SimpleFindWindow'], tops(a)); ok('적는 칸이 바로 보임', bool(u.IsWindowVisible(a.e))); v = bar(a); ok('줄에 드라이브와 폴더 둘', item(a, L) and '따로 찾을 폴더' in v and '찾지 않을 폴더' in v, len(v)); ok('처음에는 아무것도 켜 있지 않음', not any(x[0] for x in v.values()))
time.sleep(.5); s = a.st(); ok('누르기 전에는 아무것도 모으지 않음', s['docs'] == 0 and not s['busy'], s); shot(a.h, '5 처음')
click(a, L); ok('디스크가 아닌 드라이브는 물음', until(lambda: win(a.p.pid, '#32770'), 3)); shot(win(a.p.pid, '#32770'), '6 물음'); answer(a, 2); ok('취소하면 켜지 않음', not item(a, L)[1] and saved('root') == [])
click(a, L); answer(a, 1); ok('누르면 바로 모음', until(lambda: a.st()['docs'] > 0 and not a.st()['busy']) and item(a, L)[1] and saved('root') == [L + '\\'], (a.st(), saved('root'))); ok('모은 글에서 찾음', a.find('조조')['hits'] == 7, a.st()); shot(a.h, '6 켠 뒤')
click(a, L); ok('끌 때는 묻지 않음', tops(a) == ['SimpleFindWindow'], tops(a)); ok('끄면 모은 글이 없어짐', until(lambda: a.st()['docs'] == 0) and not item(a, L)[1] and saved('root') == [], (a.st(), saved('root')))
ok('끄면 파일에도 남지 않음', until(lambda: not any('조조'.encode() in p.read_bytes() for p in D.glob('*.bin')) and len(list(D.glob('text-*.bin'))) == 1), [(p.name, p.stat().st_size) for p in D.glob('*.bin')]); a.close()
a = App(f'root={L}\\', f'skip={L}\\비밀', f'root={N}'); s = a.find('조조'); until(lambda: a.st()['docs'] > 0 and not a.st()['busy']); v = bar(a); ok('폴더 수를 보임', '따로 찾을 폴더 1' in v and '찾지 않을 폴더 1' in v, list(v)[-2:]); n = a.st()['hits']
click(a, '찾지 않을 폴더'); pickup(a, DOWN); shot(win(a.p.pid, '#32768'), '7 찾지 않을 폴더'); [(u.PostMessageW(a.h, 0x100, k, 0), time.sleep(.2)) for k in (ENTER,)]; ok('찾지 않을 폴더를 메뉴에서 뺌', until(lambda: a.st()['hits'] == n + 2) and saved('skip') == [], (n, a.st(), saved('skip')))
click(a, '따로 찾을 폴더'); pickup(a, DOWN, ENTER); ok('따로 찾을 폴더를 메뉴에서 뺌', until(lambda: saved('root') == [L + '\\']) and '따로 찾을 폴더' in bar(a), saved('root'))
u.SetWindowPos(a.h, None, 0, 0, 300, 200, 6); time.sleep(.4); r = W.RECT(); u.GetWindowRect(a.h, ctypes.byref(r)); ok('좁히면 다음 줄로 넘어감', all(x[1] < r.right - r.left for x in bar(a).values()) and len({x[2] for x in bar(a).values()}) > 1, bar(a) and ''); shot(a.h, '10 좁게'); ok('찾을 곳을 쓴 뒤 닫기', a.close() < 3, a.took)
D = T / '밝게'; a = App('theme=light', f'root={L}\\'); a.find('조조'); subprocess.run(['subst', L, '/d']); u.SendMessageW(a.h, 0x219, 7, None); time.sleep(.5); ok('드라이브를 빼면 줄에서도 빠짐', not item(a, L) and '따로 찾을 폴더 1' in bar(a), list(bar(a))[-2:]); shot(a.h, '11 밝게'); a.close()
print('실패', bad, '· 시험 폴더', T); sys.exit(bad > 0)
