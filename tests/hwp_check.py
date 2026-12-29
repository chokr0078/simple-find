"""우리가 뽑은 hwp·hwpx·docx 글을 다른 도구가 뽑은 것과 비교한다. 내용은 출력하지 않는다.   python -X utf8 tests/hwp_check.py <폴더> [개수]"""
import os, pathlib, random, re, subprocess, sys, tempfile, time, unicodedata
R = pathlib.Path(__file__).resolve().parent.parent; sys.path.insert(0, str(R.parent.parent / 'claude-skills/skills/hwp-tools/scripts'))
from hwp2txt import text_of
fs = [os.path.join(d, n) for d, _, ns in os.walk(sys.argv[1]) for n in ns if n.lower().endswith(('.hwp', '.hwpx')) and not n.startswith('~$')]; random.seed(12); N = int(sys.argv[2]) if len(sys.argv) > 2 else 150
x = [f for f in fs if f.lower().endswith('x')]; pick = random.sample([f for f in fs if not f.lower().endswith('x')], min(N, len(fs) - len(x))) + random.sample(x, min(40, len(x)))
norm = lambda s: unicodedata.normalize('NFC', re.sub(r'[\s\x00-\x1f\u200b-\u200d\ufeff\xad\u2060]+', '', s)); same = bad = 0
with tempfile.TemporaryDirectory() as T:
    L = pathlib.Path(T) / 'list'; L.write_text('\n'.join(f'{f}\t{T}\\{i}' for i, f in enumerate(pick)), 'utf8'); subprocess.run([str(R / 'target/release/probe.exe'), '--뽑기', str(L)], check=True); t = time.time()
    for i, f in enumerate(pick):
        if time.time() - t > 50: print('시간이 모자라', i, '개까지'); break
        try: b = text_of(f); b = norm(b if isinstance(b, str) else '\n'.join(b))
        except Exception as e: print('다른 도구가 못 읽음', type(e).__name__); continue
        a = norm(pathlib.Path(T, str(i)).read_text('utf8'))
        if a == b: same += 1
        else: bad += 1; print('다름', pathlib.Path(f).suffix, len(a), len(b)) if bad < 8 else None
print('같음', same, '다름', bad)
