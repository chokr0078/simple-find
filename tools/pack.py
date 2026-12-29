"""빌드한 실행 파일로 베이직과 프로 두 묶음을 만들고, 깃허브에 올릴 파일을 `dist/올릴 것` 에 모아 서명한다. 올리지는 않는다.
    python -X utf8 tools/build.py --bin SimpleFind 다음에   python -X utf8 tools/pack.py
실행 파일은 같다. 옆에 pdfium.dll 이 있으면 프로가 된다. 모아 둔 SimpleFind-data 는 건드리지 않는다.
`update.txt` 는 하나이고 프로의 파일을 모두 적는다. 베이직은 `release/basic.txt` 에 있는 것만 받으므로 새 버전으로 바꾸어도 베이직이다."""
import hashlib, pathlib, re, subprocess, sys, zipfile
R = pathlib.Path(__file__).resolve().parent.parent; sys.path.insert(0, str(R / 'tools'))
import make_release as rel
if subprocess.run([sys.executable, '-X', 'utf8', R / 'tools/licenses.py', 'check']).returncode: sys.exit(1)
P = R / 'vendor/pdfium'; SUM = re.search(r'SUM: &str = "(\w+)"', (R / 'src/pdf.rs').read_text('utf8'))[1]
line = '\n\n' + '=' * 72 + '\n'
lic = 'pdfium.dll 에 들어 있는 부품과 그 라이선스입니다. Rust 표준 라이브러리의 것은 pdfium-LICENSE-rust.html 에 있습니다.\nLicenses of the components inside pdfium.dll. Those of the Rust standard library are in pdfium-LICENSE-rust.html.' + ''.join(line + f.name + '\n' + '-' * 72 + '\n' + f.read_text('utf8', 'replace').strip() for f in sorted((P / 'licenses').iterdir(), key=lambda f: (f.name != 'pdfium.txt', f.name)) if f.suffix != '.html') + '\n'
SRC = {'SimpleFind.exe': (R / 'target/release/SimpleFind.exe').read_bytes(), 'pdfium.dll': (P / 'pdfium.dll').read_bytes(), 'pdfium-LICENSE.txt': lic.encode(), 'pdfium-LICENSE-rust.html': (P / 'licenses/rust-library.html').read_bytes(),
       'LICENSE.txt': (R / 'LICENSE').read_bytes(), 'THIRD-PARTY.txt': (R / 'release/THIRD-PARTY.txt').read_bytes(), 'README.txt': (R / 'README.md').read_bytes()}
assert hashlib.sha256(SRC['pdfium.dll']).hexdigest() == SUM, 'pdfium.dll 이 검사한 파일과 다르다'
assert str(pathlib.Path.home()).encode() not in SRC['SimpleFind.exe'], '실행 파일에 이 PC 의 폴더 이름이 있음 — tools/build.py 로 다시 빌드'


def edition(file):
    """release/<file> 의 (이름, {올릴 이름: 폴더 안의 이름})."""
    l = [x.split(' = ', 1) for x in (R / 'release' / file).read_text('utf8').splitlines() if ' = ' in x]
    return dict(l)['name'], {(w := v.split(' ', 1))[0]: w[-1] for k, v in l if k == 'file'}


if __name__ == '__main__':
    up = R / 'dist/올릴 것'; pro = edition('app.txt')[1]
    rel.make(up, rel.VERSION, rel.APP['date'], {n: SRC[n] for n in pro})
    for file, short in (('basic.txt', 'Basic'), ('app.txt', 'Pro')):      # 연장통은 나중에 만든 압축(프로)의 지문을 본다
        name, files = edition(file); assert files.items() <= pro.items(); d = R / 'dist' / name; d.mkdir(parents=True, exist_ok=True); z = up / f'SimpleFind-{short}-{rel.VERSION}.zip'
        with zipfile.ZipFile(z, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as o:
            for n, to in files.items(): (d / to).write_bytes(SRC[n]); o.writestr(f'SimpleFind-{short}/{to}', SRC[n])
        print(name, len(files), '개', f'{sum(len(SRC[n]) for n in files):,}', z.name, f'{z.stat().st_size:,}', hashlib.sha256(z.read_bytes()).hexdigest())
    print(*(p.name for p in sorted(up.iterdir())), sep=' · ')
