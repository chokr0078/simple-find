"""프로가 실제로 뽑은 PDF 글을 MuPDF 와 비교한다. 숫자만.   python -X utf8 tests/pdf_real.py <probe.exe 와 pdfium.dll 이 있는 폴더> <PDF 폴더>"""
import collections, concurrent.futures as cf, os, pathlib, re, subprocess, sys, tempfile, time, unicodedata, warnings
warnings.filterwarnings('ignore')
n = lambda s: re.sub(r'[\s\x00-\x1f\u200b-\u200d\ufeff\xad\u2010-\u2015\-]+', '', unicodedata.normalize('NFKC', s)); C = collections.Counter
def cmp(a):
    import pymupdf as M
    f, o = a; x, y = n(pathlib.Path(o).read_text('utf8')), n(''.join(p.get_text() for p in M.open(f))); han = lambda s: C(c for c in s if '가' <= c <= '힣' or '一' <= c <= '鿿'); return len(x), len(y), sum((han(y) - han(x)).values()), sum(han(y).values())
if __name__ == '__main__':
    fs = [os.path.join(d, i) for d, _, ns in os.walk(sys.argv[2]) for i in ns if i.lower().endswith('.pdf')]; fs = [f for f in fs if os.path.getsize(f) < 300 << 20]
    with tempfile.TemporaryDirectory() as T:
        J = [(f, f'{T}\\{i}') for i, f in enumerate(fs)]; K = 4; t = time.time(); ps = []
        for k in range(K): L = pathlib.Path(T, f'l{k}'); L.write_text('\n'.join('\t'.join(j) for j in J[k::K]), 'utf8'); ps.append(subprocess.Popen([os.path.join(sys.argv[1], 'probe.exe'), '--뽑기', str(L)]))
        [p.wait() for p in ps]; print('PDF', len(fs), f'프로세스 {K}개로 {time.time() - t:.0f}초', C(pathlib.Path(o + '.why').read_text() for _, o in J), flush=True)
        with cf.ProcessPoolExecutor(4) as x: R = list(x.map(cmp, J))
    g = [r for r in R if r[3] > 50]; print('한글·한자가 있는 것', len(g), '빠진 글자가 없는 것', sum(r[2] == 0 for r in g), '0.1%까지', sum(0 < r[2] <= r[3] / 1000 for r in g), '그보다 많이', [r for r in g if r[2] > r[3] / 1000], '글자', sum(r[3] for r in g), '빠진 것', sum(r[2] for r in g))
