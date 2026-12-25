# 리눅스 카카오톡 런처

Ubuntu에서 **Windows용 카카오톡**을 설치하고 실행하는 비공식 런처입니다. Wine에서 한글이 네모로 깨지거나 이모지가 흑백으로 보이는 문제와 창이 끊기는 현상을 개선하기 위해 만들었습니다.

[한 줄 설치](#한-번에-설치하기) · [이모지 미리보기](#우유-푸딩-이모지) · [수동 설치 · v1.0.1](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/tag/v1.0.1) · [설정과 복구](packaging/USAGE.md) · [소스 빌드](docs/BUILD.md)

## 주요 기능

- **간편 설치** — 명령어 한 줄로 카카오톡과 전용 Wine을 설치합니다. Bottles는 필요 없습니다.
- **한글 표시 개선** — 나눔고딕을 자동 적용해 메뉴와 파일 선택 창의 한글 깨짐을 줄입니다.
- **컬러 이모지** — 우유 푸딩 디자인과 유니코드 호환 글꼴로 하트, 국기, 조합 이모지를 표시합니다.
- **창 동작 최적화** — 카카오톡 전용 환경에서 창 크기 조절과 화면 갱신을 개선합니다.
- **브라우저 선택** — 대화에서 누른 웹 링크를 열 브라우저를 지정할 수 있습니다.

## 한 번에 설치하기

- **권장 환경** — Ubuntu 26.04 amd64, GNOME과 IBus 한글. Ubuntu 24.04 amd64는 시험 지원합니다.
- **필수 조건** — X11 또는 XWayland, 여유 공간 6 GiB 이상, 인터넷 연결, `wget`, `sudo`

실행 중인 카카오톡을 정상 종료한 뒤, Ubuntu 터미널에 아래 한 줄을 붙여 넣으세요.

```bash
(set -eu; f=$(mktemp); trap 'rm -f -- "$f"' EXIT; wget --no-config --https-only -qO "$f" https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.1/install.sh; echo '447a3f8b32bd02fff32c5760e8491067ea3a611a213b2425f369ac94aa665e32  '"$f" | sha256sum -c -; bash "$f")
```

[설치 스크립트](install.sh)가 패키지를 검증한 뒤 관리자 암호를 요청합니다. 카카오톡은 카카오에서 직접 내려받습니다. 설치 안내에 따라 로그인과 PC 인증을 마치면 다음부터 앱 메뉴의 **리눅스 카카오톡 런처**로 실행할 수 있습니다.

> 기존 Wine의 로그인 정보는 가져오지 않습니다. PC 인증은 다른 기기의 로그인에 영향을 줄 수 있습니다. Wine에서 실행한 앱도 사용자 파일에 접근할 수 있습니다.

## 우유 푸딩 이모지

설치하면 [우유 푸딩 55종](docs/BUILD.md#글꼴-검사)과 Twemoji 기반 이모지 3,908종이 자동 적용됩니다. 아래는 전용 Wine 환경에서 한글과 이모지를 함께 표시한 예시입니다.

![우유 푸딩 표정과 하트, 피부색별 인물, 태극기, 한글, 호환 이모지 미리보기](docs/milk-pudding-preview.png)

이모지 모양은 받는 사람의 기기에 따라 달라집니다. 카카오 이모티콘과 스티커는 그대로입니다.

## 설정과 문제 해결

종료 직후 다시 실행하면 기존 창이 돌아오거나 종료가 끝날 때까지 최대 60초간 상태를 확인합니다. 종료가 지연되면 강제로 닫지 않고 새 실행을 보류합니다.

| 작업 | 터미널 명령 |
| --- | --- |
| 설치 환경 점검 | `kakaotalk-linux-launcher doctor` |
| 링크를 열 브라우저 변경 | `kakaotalk-linux-launcher browser` |
| 런처 삭제 · 개인 프로필 유지 | `sudo apt remove kakaotalk-linux-launcher` |

**설치가 중단되나요?** 런처 1.0.1은 검증된 카카오톡 26.11.0.552 설치기만 사용합니다. 검사를 우회하지 말고 [최신 릴리스](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/latest)를 확인하세요.

## 라이선스와 제보

런처 코드는 [MIT](LICENSE)입니다. 우유 푸딩 원화의 권리는 제작자에게 있습니다. 글꼴과 외부 구성 요소에는 [별도 라이선스](licenses/NOTICE.md)가 적용됩니다. 카카오와 제휴하지 않은 프로젝트로 카카오톡과 로고는 배포물에 포함하지 않습니다.

문제를 제보하기 전에 [개인정보 보호 안내](SECURITY.md)를 확인하세요.
