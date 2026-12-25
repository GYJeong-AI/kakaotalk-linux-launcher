# 로컬 빌드와 검증

대상은 Ubuntu 26.04 amd64, 한국어 UTF-8 로케일, GNOME Wayland 세션의 XWayland와 IBus 한글이다. 시스템의 Wine을 바꾸거나 루트 권한으로 빌드하지 않는다. 카카오 설치 파일, 계정, 대화 데이터와 테스트 런타임은 소스 트리 바깥에 둔다. Wine prefix는 호환성 설정을 분리하며 Linux의 파일 접근 권한을 제한하는 보안 경계는 아니다.

## 준비

- Rust 1.93.1, Cargo, rustfmt, Clippy, GCC, MinGW-w64 x86_64 posix, binutils, make, flex, bison, patch, pkg-config, m4, tar, gzip, Python 3, dpkg-dev와 desktop-file-utils를 사용했다. 창 점검 도구, 임시 세션 설정 도구와 x64 imm32.dll은 MinGW GCC 13-posix로, Wine 쪽 두 공유 라이브러리는 Linux x86_64용 GCC로 만든다.
- Wine 모듈을 컴파일하려면 X11·Xext·Xrender·Xcursor·Xfixes·Xi·Xcomposite·Xrandr·Xinerama·Xxf86vm·Xkbfile·xkbregistry, fontconfig, FreeType 및 그래픽 관련 개발 헤더가 필요하다. 빌드 환경의 헤더 및 링커가 다르면 결과 지문이 바뀔 수 있다. 실행 의존성은 `packaging/{wine,extra}-depends`와 패키지의 Depends에 기록돼 있다. 실제 실행에는 나눔고딕 두 굵기와 `ko_KR.UTF-8`이 필요하다.
- 배포물을 풀었다면 `usr/share/kakaotalk-linux-launcher/source/kakaotalk-linux-launcher-source.tar.gz`를 쓰기 가능한 빈 작업 디렉터리에 풀고 그 안의 `kakaotalk-linux-launcher`로 이동한다. 아래 모든 명령은 이 위치를 기준으로 한다. 예시의 `INPUTS`는 소스 밖의 별도 디렉터리다.
- 원본은 [WineHQ의 Ubuntu resolute 저장소](https://dl.winehq.org/wine-builds/ubuntu/dists/resolute/)의 서명된 InRelease와 Sources, Packages의 체크섬을 대조한다. 확인한 키 지문은 `D43F640145369C51D786DDEA76F1A20FF987672F`다. Wine 원본 소스 압축 파일은 로컬 .deb에도 들어 있다. 원본 바이너리는 [WineHQ pool](https://dl.winehq.org/wine-builds/ubuntu/pool/main/w/wine/)에서 받는다. 스크립트가 두 입력과 ntdll의 고정 SHA-256을 확인한다.

### 빌드 전 WineHQ 원본 출처 대조

[서명된 저장소 목록 형식](https://wiki.debian.org/DebianRepository/Format)에 따라 보관한 `InRelease`, `main/binary-amd64/Packages.gz`, `main/source/Sources.gz`를 파일 이름만 유지한 채 아래의 `INPUTS`에 함께 둔다. 같은 폴더의 원본 바이너리와 소스 압축 파일을 검사한다. `KEYRING`은 그 경로에서 따로 신뢰할 수 있는 WineHQ 공개 키 파일을 가리키게 한다. 이 도구는 키나 저장소를 추가하지 않는다.

```bash
export INPUTS="$HOME/ktn-inputs"
export KEYRING=/etc/apt/keyrings/winehq-archive.gpg
python3 -IB tools/verify_archive.py "$INPUTS" "$KEYRING"
```

[gpgv](https://www.gnupg.org/documentation/manuals/gnupg/gpgv.html)로 꺼낸 서명 본문과 예상 지문만 사용한다. 두 압축 인덱스와 정확한 버전의 파일 길이·SHA-256을 차례대로 검사한다. 이 검사는 보관된 입력의 출처를 대조한다. 현재 최신판을 결정하거나 공개키의 만료·폐기 상태를 확인하지 않는다. 새 빌드의 키와 공식 목록은 별도로 재확인한다. 과거 목록에서 해당 항목을 더 이상 제공하지 않으면 파일을 임의 대체하지 않는다.

## 전용 Wine과 실행기

빌드 호스트는 26.04 amd64다. Ubuntu 24.04에서 실행할 때는 같은 버전의 WineHQ noble 패키지에서 winedmo.so와 winewayland.so를 추가 검증한다. 설치기에 필요한 WoW64는 그대로 유지한다. 오프라인 준비 시 wine-devel-amd64_12.0~rc2~noble-1_amd64.deb도 원본 deb 옆에 둔다. 전용 X11 경로만 지원한다.

```bash
export INPUTS="$HOME/ktn-inputs"
bash tools/build_wine.sh "$INPUTS/wine_12.0~rc2~resolute.orig.tar.gz" \
  "$INPUTS/wine-devel_12.0~rc2~resolute-1_amd64.deb"
(cd build/wine && sha256sum -c ../../wine-patches/modules.sha256)
cargo fetch --locked
cargo fmt --check
cargo clippy --locked --offline --all-targets --features tuned -- -D warnings
cargo test --locked --offline --features tuned
python3 -IB tools/test_package.py
cargo build --release --locked --offline --features tuned
bash tools/package.sh "$INPUTS/wine_12.0~rc2~resolute.orig.tar.gz"
(cd dist && sha256sum -c ./*.deb.sha256)
python3 -IB tools/audit_package.py dist/kakaotalk-linux-launcher_1.0.1-1_amd64.deb "${CARGO_TARGET_DIR:-target}/release/kakaotalk-linux-launcher"
python3 -IB tests/test_web.py "${CARGO_TARGET_DIR:-target}/release/kakaotalk-linux-launcher"
```

## 글꼴 검사

기본 빌드에는 저장소의 `MilkPuddingCompat.ttf`와 `PuddingSymbols.ttf`가 포함된다. 원본 그림 파일은 배포하지 않는다. [사용 조건](../licenses/NOTICE.md#milk-pudding)을 확인한다.

우유 푸딩 디자인이 적용되는 55개 표기는 다음과 같다.

🙂 😢 🩵 👩‍🔧 🐱 🌸 😀 ❤️ 🧡 💛 💚 💙 💜 🖤 🤎 🤍 🩷 🩶 👩🏻‍🔧 👩🏼‍🔧 👩🏽‍🔧 👩🏾‍🔧 👩🏿‍🔧 🇰🇷 1️⃣ 👨‍👩‍👧‍👦 👩 👩🏻 👩🏼 👩🏽 👩🏾 👩🏿 🔧 👨 👧 👦 🫫 🫹 🫹🏻 🫹🏼 🫹🏽 🫹🏾 🫹🏿 🫺 🫺🏻 🫺🏼 🫺🏽 🫺🏾 🫺🏿 🫌 🫝 🛙 🪋 🪌 🪍

아래 유니코드 18.0 시험 파일과 Python 가상 환경을 준비한 뒤 다음을 실행한다.

```bash
"$INPUTS/venv/bin/python" -IB tools/audit_font.py "$INPUTS/emoji-test.txt"
```

두 글꼴의 SHA-256과 패밀리 이름, 55개 원화의 색상 레이어 연결, HarfBuzz의 단일 글리프 조합을 검사한다. 완전 수식 3,963개, 최소 수식 1,029개, 미수식 243개는 같은 디자인의 다른 표기를 포함한다. 실제 앱의 글꼴 선택과 편집 동작은 별도 검증 대상이다.

## 선택 사항인 대체 글꼴 빌드

공개 소재만으로 KTN Color와 KTN Symbols를 만드는 도구도 제공한다. 결과물은 `build/fonts`에만 생성된다. 기본 패키지에는 포함되지 않는다. 아래 입력과 고정된 결과 해시를 사용한다.

- [Twemoji Mozilla v0.7.0](https://github.com/mozilla/twemoji-colr/releases/tag/v0.7.0)의 Twemoji.Mozilla.ttf
- [Unicode 18.0 공식 emoji-test.txt](https://www.unicode.org/Public/18.0.0/emoji/emoji-test.txt)
- [Twemoji 17.0.3](https://github.com/jdecked/twemoji/releases/tag/v17.0.3)의 태그 소스 tar.gz
- [Unicode 18 선택자 파일](https://www.unicode.org/Public/18.0.0/ucd/emoji/emoji-variation-sequences.txt), SHA-256 ff1707564aa1f1b2fcf4ec92d609d4cb26940bc0d4dcf07f5328ad6879e84da3
- [Google Fonts Noto Emoji](https://github.com/google/fonts/tree/main/ofl/notoemoji) 3.002 가변 글꼴을 NotoEmoji.ttf로 저장한다. SHA-256 de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551. 라이선스는 동봉한 NotoEmoji-OFL.txt에 있다. 기본 굵기 400의 윤곽을 추려 문자용 기호 글꼴로 분리한다. 나눔고딕 원본을 변경하지 않는다.

```bash
python3.12 -m venv "$INPUTS/venv"
"$INPUTS/venv/bin/python" -m pip install -r tools/requirements.txt
PYTHON="$INPUTS/venv/bin/python" bash tools/build_fonts.sh \
  "$INPUTS/Twemoji.Mozilla.ttf" "$INPUTS/emoji-test.txt" \
  "$INPUTS/twemoji-17.0.3.tar.gz" "$INPUTS/emoji-variation-sequences.txt" "$INPUTS/NotoEmoji.ttf"
```
