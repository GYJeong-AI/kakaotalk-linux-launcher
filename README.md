# 리눅스 카카오톡 런처

Ubuntu에서 **Windows용 카카오톡**을 설치하고 실행하는 비공식 런처입니다. 전용 Wine과 나눔고딕, 컬러 이모지를 자동 설정합니다. Wine이나 Bottles를 따로 설치할 필요가 없습니다.

[수동 설치 · v1.0.0](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/tag/v1.0.0) · [설정과 복구](packaging/USAGE.md) · [소스 빌드](docs/BUILD.md)

## 한 번에 설치하기

- **권장 환경** — Ubuntu 26.04 amd64, GNOME과 IBus 한글. Ubuntu 24.04 amd64는 시험 지원합니다.
- **필수 조건** — X11 또는 XWayland, 여유 공간 6 GiB 이상, 인터넷 연결, `wget`, `sudo`

실행 중인 카카오톡을 정상 종료한 뒤, Ubuntu 터미널에 아래 한 줄을 붙여 넣으세요.

```bash
(set -eu; f=$(mktemp); trap 'rm -f -- "$f"' EXIT; wget --no-config --https-only -qO "$f" https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/download/v1.0.0/install.sh; echo '29d73dfc49cd56790c851fbc200265b71851a90bb6f2bd54552f4f29fd9269e1  '"$f" | sha256sum -c -; bash "$f")
```

[설치 스크립트](install.sh)가 패키지를 검증한 뒤 관리자 암호를 요청합니다. 카카오톡은 카카오에서 직접 내려받습니다. 설치 안내에 따라 로그인과 PC 인증을 마치면 다음부터 앱 메뉴의 **리눅스 카카오톡 런처**로 실행할 수 있습니다.

> 기존 Wine의 로그인 정보는 가져오지 않습니다. PC 인증은 다른 기기의 로그인에 영향을 줄 수 있습니다. Wine에서 실행한 앱도 사용자 파일에 접근할 수 있습니다.

## 설정과 문제 해결

| 작업 | 터미널 명령 |
| --- | --- |
| 설치 환경 점검 | `kakaotalk-linux-launcher doctor` |
| 링크를 열 브라우저 변경 | `kakaotalk-linux-launcher browser` |
| 런처 삭제 · 개인 프로필 유지 | `sudo apt remove kakaotalk-linux-launcher` |

**설치가 중단되나요?** 런처 1.0.0은 검증된 카카오톡 26.11.0.552 설치기만 사용합니다. 검사를 우회하지 말고 [최신 릴리스](https://github.com/GYJeong-AI/kakaotalk-linux-launcher/releases/latest)를 확인하세요.

**이모지가 다르게 보이나요?** [우유 푸딩 55종](docs/BUILD.md#글꼴-검사)과 Twemoji 기반 3,908종을 지원합니다. 상대방에게는 해당 기기의 디자인이 보입니다. 카카오 이모티콘과 스티커는 그대로입니다.

## 라이선스와 제보

런처 코드는 [MIT](LICENSE)입니다. 우유 푸딩 원화의 권리는 제작자에게 있습니다. 글꼴과 외부 구성 요소에는 [별도 라이선스](licenses/NOTICE.md)가 적용됩니다. 카카오와 제휴하지 않은 프로젝트로 카카오톡과 로고는 배포물에 포함하지 않습니다.

문제를 제보하기 전에 [개인정보 보호 안내](SECURITY.md)를 확인하세요.
