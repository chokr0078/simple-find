"""정보 창과 업데이트 시험을 두 판에 돌린다. 심플찾기가 켜져 있어도 섞이지 않게 보이지 않는 데스크톱에서 한다.
    python <claude-skills>/tools/hidden_desktop/hidden_desktop.py --초 100 python -X utf8 tests/about_both.py 베이직|프로 <빈 폴더, 영문 경로>"""
import pathlib, runpy, sys
R = pathlib.Path(__file__).resolve().parent.parent; sys.path.insert(0, str(R / 'tools'))
import make_release as rel, pack
name, files = pack.edition({'베이직': 'basic.txt', '프로': 'app.txt'}[sys.argv.pop(1)])
rel.FILES = files; rel.DIST = R / 'dist' / name; rel.APP['name'] = name
if 'pdfium.dll' not in files:      # 진짜 update.txt 에는 프로의 파일도 적혀 있다. 베이직이 그것을 받으면 시험의 「나머지는 그대로」가 실패한다
    make = rel.make; rel.make = lambda to, version, date, fs, id=rel.APP['id']: make(to, version, date, {**fs, 'pdfium.dll': b'pro only'}, id)
runpy.run_path(str(R / 'tests/about_check.py'), run_name='__main__')
