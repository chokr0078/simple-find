"""아이콘 — 보라 바탕에 글이 적힌 종이와 노란 돋보기. 흰 종이만 두면 흰 배경에 묻힌다.   python -X utf8 res/make_icon.py"""
import pathlib
from PIL import Image, ImageDraw
HERE = pathlib.Path(__file__).parent
im = Image.new('RGBA', (1024, 1024)); d = ImageDraw.Draw(im)
d.rounded_rectangle([40, 40, 984, 984], 180, fill=(112, 66, 168))
d.rounded_rectangle([190, 150, 690, 874], 50, fill=(250, 248, 240))
for i, (w, c) in enumerate([(350, 0), (350, 1), (200, 0), (180, 0)]): d.rounded_rectangle([262, 250 + i * 140, 262 + w, 310 + i * 140], 24, fill=(255, 196, 50) if c else (150, 150, 168))
d.line([(770, 770), (880, 880)], fill=(255, 196, 50), width=100); d.ellipse([835, 835, 925, 925], fill=(255, 196, 50))
d.ellipse([470, 470, 830, 830], fill=(222, 238, 250), outline=(255, 196, 50), width=66)
S = [16, 20, 24, 32, 40, 48, 64, 128, 256]; small = [im.resize((s, s), Image.LANCZOS) for s in S]
small[-1].save(HERE / 'app.ico', sizes=[(s, s) for s in S], append_images=small[:-1])
