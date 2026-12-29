"""일부러 망가뜨린 PDF 를 모아도 끝까지 가는지 본다.   python -X utf8 tests/pdf_broken.py <probe.exe 와 pdfium.dll 이 있는 폴더> <PDF 폴더> <망가진 것을 둘 빈 폴더>"""
import pathlib, random, subprocess, sys, time
E, S, T = map(pathlib.Path, sys.argv[1:4]); random.seed(7); src = sorted(p for p in S.rglob('*.pdf') if 20000 < p.stat().st_size < 700000)[:12]; (T / '망가진').mkdir(parents=True, exist_ok=True)
for i in range(180):
    b = bytearray(src[i % len(src)].read_bytes()); k = i % 3
    if k == 0: b = b[:random.randrange(100, len(b))]
    elif k == 1:
        for _ in range(random.choice([5, 50, 800])): b[random.randrange(len(b))] = random.randrange(256)
    else: a = random.randrange(len(b)); del b[a:a + random.randrange(1, 9000)]
    (T / '망가진' / f'{i}.pdf').write_bytes(b)
t = time.time(); r = subprocess.run([str(E / 'probe.exe'), str(T / '색인'), str(T / '망가진'), '--', '이'], capture_output=True, timeout=500); print('망가뜨린 PDF 180개 끝난 코드', r.returncode, f'{time.time() - t:.0f}초', *r.stdout.decode('utf8').split('\n')[1:3])
