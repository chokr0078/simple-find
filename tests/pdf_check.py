"""PDFium 과 MuPDF 가 뽑은 글을 비교한다. 숫자만 낸다. pypdfium2·pymupdf 가 깔린 파이썬으로 돌린다.   python -X utf8 tests/pdf_check.py <PDF 폴더>"""
import os, re, sys, time, unicodedata, collections, warnings, concurrent.futures as cf
warnings.filterwarnings('ignore')
norm = lambda s: re.sub(r'[\s\x00-\x1f\u200b-\u200d\ufeff\xad\u2060\ufffe\uffff\ufffd]+', '', unicodedata.normalize('NFKC', s))
def one(f):
    import pypdfium2 as P, pymupdf as M
    t = time.perf_counter()
    try:
        d = P.PdfDocument(f); a = ''.join(p.get_textpage().get_text_range() for p in d); n = len(d)
    except Exception as e: return f, 'pdfium ' + type(e).__name__, 0, 0, 0, 0, 0, 0, 0
    t = time.perf_counter() - t
    try: b = ''.join(p.get_text() for p in M.open(f))
    except Exception as e: return f, 'mupdf ' + type(e).__name__, n, len(a), 0, 0, 0, t, 0
    a, b = norm(a), norm(b); A, B = collections.Counter(a), collections.Counter(b)
    miss = sum((B - A).values()); han = [c for c in B if '가' <= c <= '힣' and B[c] >= 5 and A[c] == 0]
    g = list({b[k:k+6] for k in range(0, len(b) - 5, 7)})[:2000]; hit = sum(x in a for x in g) / max(1, len(g))
    return f, 'ok', n, len(a), len(b), miss, hit, t, len(han)
if __name__ == '__main__':
    fs = [os.path.join(d, n) for d, _, ns in os.walk(sys.argv[1]) for n in ns if n.lower().endswith('.pdf')]
    big = [f for f in fs if os.path.getsize(f) >= 60e6]; fs = [f for f in fs if os.path.getsize(f) < 60e6]
    print('PDF', len(fs), '· 60MB 넘어 뺀 것', len(big), flush=True); t = time.time(); R = []
    x = cf.ProcessPoolExecutor(6); J = [x.submit(one, f) for f in fs]
    try:
        for j in cf.as_completed(J, timeout=75): R.append(j.result())
    except cf.TimeoutError: print('시간이 모자라 멈춤')
    for p in list((x._processes or {}).values()): p.kill() if len(R) < len(fs) else None
    print('끝낸 것', len(R), f'{time.time()-t:.0f}초', collections.Counter(r[1] for r in R)); g = [r for r in R if r[1] == 'ok' and r[4] > 50]
    print('쪽', sum(r[2] for r in R), '· 글 있는 것', len(g), '· 글 없는 것', sum(r[1] == 'ok' and r[4] <= 50 for r in R), '· PDFium만 글을 찾은 것', sum(r[1]=='ok' and r[4] <= 50 < r[3] for r in R))
    print('이어진 여섯 글자 일치 — 99%이상', sum(r[6] >= .99 for r in g), '95~99', sum(.95 <= r[6] < .99 for r in g), '95미만', sum(r[6] < .95 for r in g))
    print('MuPDF 글자 가운데 PDFium에 없는 것', sum(r[5] for r in g), '/', sum(r[4] for r in g), '· 통째로 빠진 한글 글자가 있는 파일', sum(r[8] > 0 for r in g))
    print('PDFium 걸린 시간 합', round(sum(r[7] for r in R), 1), '초, 가장 오래', sorted((round(r[7], 1), r[2]) for r in R)[-3:])
    for r in sorted(g, key=lambda r: r[6])[:14]: print(f'일치 {r[6]:.3f} 쪽 {r[2]} 글자 {r[3]}/{r[4]} 없는 것 {r[5]} 빠진 한글 {r[8]}')
