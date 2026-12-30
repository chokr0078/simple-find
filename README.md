# 심플찾기 (Simple Find)

문서 안에 적힌 글을 컴퓨터 전체에서 찾아, 그 문장을 앞뒤 글과 함께 보여 주는 윈도용 프로그램입니다. 한글이나 오피스가 없어도 됩니다.

| 판 | 찾는 형식 |
|---|---|
| 심플찾기 베이직 | hwp, hwpx, docx, pptx, xlsx, txt, md |
| 심플찾기 프로 | 베이직의 형식 모두와 pdf |

두 판 모두 무료입니다. PDF를 찾지 않는다면 크기가 작은 베이직을 쓰세요.

- 컴퓨터 전체, 드라이브 하나, 폴더 하나 가운데 골라서 찾습니다.
- 조사가 붙은 말이나 낱말 가운데 글자도 찾습니다.
- 큰따옴표로 묶으면 적은 그대로만 찾습니다.
- 파일 이름으로도 찾고, 이름의 초성만 적어도 됩니다.
- 윈도 화면 언어가 한국어면 한국어로, 아니면 영어로 나옵니다. 메뉴에서 바꿀 수 있습니다.

쓰다가 마음에 드시면 [깃허브 저장소](https://github.com/chokr0078/simple-find)에서 스타(Star)를 눌러 주세요.

## 받기

[가장 새 버전 받기](https://github.com/chokr0078/simple-find/releases/latest) · [화면 사진과 자세한 설명](https://tools.chokyoungrae.com/tools/simple-find/)

**English** — Simple Find searches inside your documents (docx, xlsx, pptx, hwp, txt, md, and pdf with Pro) and shows the sentence it found. The program is in English unless Windows is in Korean. [Download](https://github.com/chokr0078/simple-find/releases/latest) · [Details in English](https://tools.chokyoungrae.com/en/tools/simple-find/)

## 쓰는 법

설치는 없습니다. 폴더째 원하는 곳에 두고 `SimpleFind.exe`를 실행하세요. 프로는 `pdfium.dll`이 같은 폴더에 그대로 있어야 합니다.

맨 위 「찾을 곳」 줄에서 찾을 드라이브를 누르면 바로 문서의 글을 모으기 시작합니다. 누르기 전에는 아무 문서도 읽지 않습니다. 폴더 하나만 찾으려면 「따로 찾을 폴더」에, 빼고 싶은 폴더는 「찾지 않을 폴더」에 넣습니다. 드라이브를 다시 누르면 꺼지고, 거기서 모은 글도 바로 지워집니다. 처음 한 번은 문서의 글을 모으느라 시간이 걸립니다. 그 뒤로는 켜 있는 동안 바뀐 문서를 바로 따라가고, 꺼져 있는 동안 바뀐 것은 다음에 켤 때 따라잡습니다.

| 하는 일 | 방법 |
|---|---|
| 문서 고르기 | ↑ ↓ |
| 문서 열기 | Enter |
| 문서가 있는 폴더 열기 | Ctrl+Enter |
| 다음, 앞의 찾은 곳 | F3, Shift+F3 |
| 바뀐 문서 다시 살피기 | F5 |
| 찾을 말 지우기 | Esc |

## 모아 둔 글

빠르게 찾으려고 문서의 글을 `SimpleFind-data` 폴더에 모아 둡니다. 이 폴더에는 **문서에 적힌 글이 그대로** 들어 있으니 프로그램 폴더를 다른 사람에게 줄 때는 지우고 주세요. 보통은 프로그램 폴더 안에 생기고, 거기에 쓸 수 없으면 `%LOCALAPPDATA%` 의 `SimpleFind`(베이직)나 `SimpleFind Pro`(프로) 폴더에 생깁니다. 지우면 처음부터 다시 모읍니다. 원래 문서는 읽기만 하고 고치지 않습니다.

찾을 곳에서 뺀 드라이브와 폴더의 글은 파일에서도 바로 지웁니다. 문서를 고치거나 지우면 전에 모은 글은 찾기에서 바로 빠지지만, 파일에는 한동안 남았다가 한꺼번에 정리됩니다.

## 찾지 못하는 것

- 그림만 든 PDF(스캔한 책 등), 암호가 걸린 문서
- 엑셀에 숫자로 넣은 금액과 날짜. 글자로 적힌 것만 찾습니다
- 300MB가 넘는 문서와 100MB가 넘는 txt, md
- 옛 형식인 doc, xls, ppt, hml, 한글 3.0 이전의 hwp, 배포용 hwp
- 원드라이브처럼 인터넷에만 있고 컴퓨터에 내려받지 않은 파일. 구글 드라이브가 만든 드라이브(G: 따위)는 켤 때 한 번 묻고, 켜면 글을 모으는 동안 파일을 내려받을 수 있습니다
- 윈도와 프로그램이 쓰는 폴더 안의 파일(`Windows`, `Program Files`, `AppData` 등)
- USB와 네트워크 드라이브. 「따로 찾을 폴더」에 넣으면 찾습니다

읽지 못한 문서는 메뉴의 「못 읽은 문서 보기」에 이유와 함께 나옵니다. 글꼴 때문에 글자 일부가 빠진 PDF는 「일부만 읽음」이라고 표시합니다.

## 정보와 새 버전

메뉴에서 「정보…」를 누르면 버전과 라이선스가 나옵니다. 하루에 한 번 깃허브에 접속해 새 버전이 있는지 봅니다. 보내는 정보는 프로그램 이름뿐이고, 「정보」에서 끌 수 있습니다. 문서와 찾은 말은 밖으로 보내지 않습니다. 새 버전은 알리기만 하며, 「받아서 바꾸기」를 누를 때만 받습니다.

## 백신이 경고할 때

0.1.0 판의 파일을 여러 백신으로 검사하는 [VirusTotal](https://www.virustotal.com)에 올린 결과입니다(2026년 12월 29일 확인). 0.1.1 판은 Microsoft Defender로만 검사했고, 걸린 것이 없습니다.

`SimpleFind.exe`는 백신 70곳 가운데 **69곳이 정상으로 판단했고, Microsoft 한 곳만 경고했습니다.** 프로에 든 `pdfium.dll`은 검사한 백신 70곳이 모두 정상으로 판단했습니다.

**이런 경고는 잘못된 것(오탐)입니다.** 바이러스나 정보를 빼내는 기능은 없습니다.

- **Microsoft**의 경고 이름은 `Trojan:Win32/Wacatac.B!ml`입니다. `ml`은 기계 학습(machine learning)을 뜻합니다. 파일의 특징만 보고 짐작한 결과라는 표시입니다.
- 윈도 11에 든 Microsoft Defender로 직접 검사했을 때는 걸리지 않았습니다. 그래도 컴퓨터에 따라 윈도가 받는 것을 막을 수 있습니다.
- 개인이 만든 새 프로그램이라 받은 사람이 적고, 만든 곳을 증명하는 유료 전자 서명이 없습니다. 짐작으로 검사하는 백신은 이런 파일을 의심하곤 합니다.
- 소스 코드를 모두 공개하니 무엇을 하는 프로그램인지 누구나 확인할 수 있습니다.
- 이 저장소의 [Releases](https://github.com/chokr0078/simple-find/releases) 와 [연장통(= 툴박스)](https://tools.chokyoungrae.com/)에서 받은 파일에만 해당하는 말입니다. 다른 곳에서 받았다면 지우고 다시 받으세요. 백신은 끄지 마세요.

**Antivirus warnings** — Results for version 0.1.0 on [VirusTotal](https://www.virustotal.com), checked on December 29, 2026. Version 0.1.1 was scanned only with Microsoft Defender, which found nothing. `SimpleFind.exe`: **69 of 70 engines found nothing. Only Microsoft gave a warning.** `pdfium.dll` (Pro only): none of the 70 engines gave a warning. **Such a warning is a false alarm.** The program contains no virus and nothing that steals your information. **Microsoft** reported `Trojan:Win32/Wacatac.B!ml`. The `ml` stands for machine learning. It means the result is a guess based on what the file looks like. Microsoft Defender in Windows 11 found nothing when I scanned the file with it. Even so, Windows may block the download on some computers. It is a new program by one person, so few people have downloaded it, and it has no paid digital signature to prove who made it. Engines that rely on guesses often suspect such files. All of the source code is public, so anyone can check what the program does. This applies only to files from this repository's Releases page or the Toolbox (= Yeonjangtong) site. Please keep your antivirus on.

## 직접 만들기

Rust(MSVC)와 윈도 SDK가 있으면 됩니다.

```
python -X utf8 tools/build.py --bin SimpleFind
```

만든 `target/release/SimpleFind.exe`는 베이직입니다. 옆에 `vendor/pdfium/pdfium.dll`을 두면 프로가 됩니다.

## 라이선스

심플찾기는 MIT 라이선스입니다. 실행 파일에 들어간 공개 부품의 라이선스는 `THIRD-PARTY.txt`에 있습니다. 프로에 함께 든 [PDFium](https://pdfium.googlesource.com/pdfium/)의 라이선스는 `pdfium-LICENSE.txt`와 `pdfium-LICENSE-rust.html`에 있습니다.
