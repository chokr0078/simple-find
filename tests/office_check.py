"""pptx 는 python-pptx 로 만들어, hwpx 와 xlsx 는 있는 파일로 뽑은 글이 빠지지 않았는지 본다. 글은 내지 않고 숫자만 낸다.   python -X utf8 tests/office_check.py <빈 폴더> <찾을 폴더 …>"""
import pathlib, re, subprocess, sys, unicodedata, zipfile
import xml.etree.ElementTree as X, openpyxl
from pptx import Presentation
from pptx.util import Inches as I
R = pathlib.Path(__file__).resolve().parent.parent; T = pathlib.Path(sys.argv[1]).resolve(); T.mkdir(parents=True)
flat = lambda s: re.sub(r'\s+', '', unicodedata.normalize('NFC', s)); jobs = []
d = Presentation(); s = d.slides.add_slide(d.slide_layouts[1]); s.shapes.title.text = '첫 쪽 제목'; s.placeholders[1].text = '첫 항목\n둘째 항목 & 기호 <꺾쇠>'; s.notes_slide.notes_text_frame.text = '발표할 때 볼 글'
s = d.slides.add_slide(d.slide_layouts[5]); s.shapes.title.text = '둘째 쪽'; t = s.shapes.add_table(2, 2, I(1), I(2), I(4), I(1)).table; [setattr(t.cell(a, b), 'text', f'칸{a}{b}') for a in (0, 1) for b in (0, 1)]; q = s.shapes.add_textbox(I(1), I(4), I(4), I(1)).text_frame.paragraphs[0]
for x in ('나누어 ', '적은 ', '문장'): q.add_run().text = x
d.save(T / 'a.pptx'); jobs.append((T / 'a.pptx', ['첫 쪽 제목', '첫 항목', '둘째 항목 & 기호 <꺾쇠>', '발표할 때 볼 글', '둘째 쪽', '칸00', '칸11', '나누어 적은 문장']))
for root in sys.argv[2:]:
    for f in pathlib.Path(root).rglob('*'):
        if '_삭제' in str(f) or f.name.startswith('~$'): continue
        if f.suffix.lower() == '.hwpx' and f.is_file():
            z = zipfile.ZipFile(f); jobs.append((f, [''.join(t.itertext()) for n in z.namelist() if re.fullmatch(r'Contents/section\d+\.xml', n) for t in X.fromstring(z.read(n)).iter() if t.tag.endswith('}t')]))
        elif f.suffix.lower() == '.xlsx' and f.is_file(): jobs.append((f, [c for w in openpyxl.load_workbook(f, read_only=True) for r in w.iter_rows(values_only=True) for c in r if isinstance(c, str) and not c.startswith('=')]))
(T / 'l').write_text('\n'.join(f'{f}\t{T}\\{i}' for i, (f, _) in enumerate(jobs)), 'utf8'); subprocess.run([str(R / 'target/release/probe.exe'), '--뽑기', str(T / 'l')], check=True); bad = 0
for i, (f, want) in enumerate(jobs): got = flat((T / str(i)).read_text('utf8')); miss = [w for w in want if flat(w) not in got]; bad += bool(miss); print(f.suffix, '조각', len(want), '빠진 것', len(miss), (T / f'{i}.why').read_text())
print('빠진 파일', bad)
