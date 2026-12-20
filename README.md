# 리눅스 카카오톡 런처

**1.0.0** · Ubuntu 24.04 및 26.04 · amd64

Ubuntu에서 공식 Windows용 카카오톡을 실행하는 비공식 런처입니다. 전용 Wine과 나눔고딕, 우유 푸딩 컬러 이모지를 함께 준비합니다. 시스템 Wine이나 Bottles를 따로 설치할 필요가 없습니다. 카카오와 제휴 관계가 없습니다.

## 한 번에 설치하기

Ubuntu 데스크톱의 터미널에서 아래 한 줄을 복사해 실행하세요. 약 6 GiB 이상의 여유 공간과 인터넷 연결, wget, sudo, X11 또는 XWayland가 필요합니다.

```bash
(set -eu; f=$(mktemp); trap 'rm -f -- "$f"' EXIT; wget --no-config --https-only -qO "$f" https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.0/install.sh; echo '29d73dfc49cd56790c851fbc200265b71851a90bb6f2bd54552f4f29fd9269e1  '"$f" | sha256sum -c -; bash "$f")
```

1. 설치 도구가 [스크립트](install.sh)의 지문과 릴리스 패키지의 SHA-256을 확인합니다. Ubuntu 패키지와 필요한 의존성을 설치할 때 관리자 암호를 요청합니다. 한국어 로케일이 없으면 한국어 언어 팩도 설치합니다.
2. 일반 사용자 권한으로 [카카오의 공식 Windows 설치기](https://www.kakaocorp.com/page/service/all)와 WineHQ 런타임을 받습니다. 공식 설치기에 현재 사용자용 설치 안내가 표시되면 내용을 확인하세요.
3. 로그인과 PC 인증은 직접 진행하세요. 기기 인증은 기존 로그인에 영향을 줄 수 있습니다. 다음부터 앱 메뉴의 **리눅스 카카오톡 런처**를 선택하면 됩니다.

[설치 패키지 직접 받기](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.0/kakaotalk-linux-launcher_1.0.0-1_amd64.deb) · [검증값](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.0/SHA256SUMS) · [설정과 복구](packaging/USAGE.md) · [소스 빌드](docs/BUILD.md)

## 우유 푸딩 이모지

기본 설치 시 카카오톡 전용 Wine 프로필에 **우유 푸딩**과 문자용 기호 글꼴을 자동 등록합니다. 시스템 글꼴 설정은 그대로 유지됩니다.

- 🩵 · 👩‍🔧 · 🇰🇷 · 🙂 · 🐱 · 🌸 등 피부색 변형을 포함한 55개 표기에 우유 푸딩 디자인을 적용합니다.
- 유니코드 18.0의 완전 수식 표기 3,963개 중 나머지 3,908개는 Twemoji 기반 호환 그림으로 표시합니다. [검사 방법과 전체 우유 푸딩 목록](docs/BUILD.md#글꼴-검사)을 참고하세요.
- 보낸 글자의 유니코드 값은 유지됩니다. 상대방 화면에는 상대방 기기의 디자인이 표시됩니다. 카카오 이모티콘과 스티커는 그대로입니다.
- 문자 스타일 선택자나 앱의 자체 렌더링에 따라 흑백으로 표시될 수 있습니다. 여러 문자를 묶은 이모지는 입력기에서 백스페이스로 하나씩 지워질 수 있습니다.

## 지원 범위

| 환경 | 지원 상태 |
| --- | --- |
| Ubuntu 26.04 amd64 | 주 대상은 GNOME Wayland의 XWayland와 IBus 한글입니다. |
| Ubuntu 24.04 amd64 | 시험 지원입니다. 전체 GNOME 세션과 실제 로그인 후의 동작은 미검증입니다. |
| 기타 X11 데스크톱 | GNOME 전용 최적화를 제한합니다. 호환성은 미검증입니다. |
| Ubuntu 22.04, ARM, 그 외 배포판 | 지원하지 않습니다. |

공식 카카오톡 26.11.0.552와 x64 Qt 6.10.3 UI, Wine 12.0-rc2를 기준으로 합니다. 카카오가 설치기를 교체하면 검사에 실패할 수 있습니다. 이때는 공식 앱의 버전에 맞춘 런처 업데이트가 필요합니다. 임의의 설치기나 검증 우회 옵션을 사용하지 마세요.

기본 실행은 KTN13이며 기존 모양의 독·트레이 아이콘은 [선택 설정](packaging/USAGE.md)입니다. 기존 Wine의 로그인 정보를 가져오지 않습니다. Wine 앱도 일반 사용자 파일에 접근할 수 있습니다. 다른 환경에서 실행한 카카오톡은 먼저 정상 종료하세요.

## 문제 해결 및 삭제

- `kakaotalk-linux-launcher doctor`로 필요한 패키지와 로케일, 화면 연결을 검사합니다. 설치 패키지가 검색되지 않으면 Ubuntu의 universe 저장소와 패키지 목록을 확인하세요.
- 웹 링크를 열 브라우저는 앱 메뉴에서 설정하거나 `kakaotalk-linux-launcher browser`로 바꿀 수 있습니다.
- 종료한 뒤 `sudo apt remove kakaotalk-linux-launcher`로 런처를 제거합니다. 개인 프로필과 사용자별 아이콘·메뉴 등록 파일은 보존됩니다.

## 라이선스

실행기 자체 코드에는 [MIT](LICENSE)를 적용합니다. 우유 푸딩 원화의 권리는 제작자에게 있으며, 런처에 포함된 글꼴의 사용·배포 범위는 [별도 조건](licenses/NOTICE.md#milk-pudding)에 따릅니다. Wine 수정분과 외부 글꼴, 라이브러리는 [각 구성 요소의 라이선스](licenses/NOTICE.md)를 따릅니다. 카카오톡 프로그램과 카카오 로고는 배포물에 포함하지 않습니다. 제보 전 [개인정보 보호 안내](SECURITY.md)를 읽어 주세요.
