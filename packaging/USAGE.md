# 리눅스 카카오톡 런처 1.0.0 사용과 복구

한국어 UTF-8 로케일과 나눔고딕, 여유 공간 6 GiB 이상을 준비합니다. 런타임을 추가할 때마다 별도 공간이 필요합니다. 의존성 설치에는 Ubuntu의 universe 저장소가 필요할 수 있습니다.

앱 메뉴에서 리눅스 카카오톡 런처를 열고 자동 설치를 선택합니다. 미리 받은 공식 설치 파일을 직접 지정할 수도 있습니다. 처음에는 WineHQ에서 전용 Wine을, DigiCert에서 인증서 폐기 목록을 받을 수 있어야 합니다. 설치기 지문, 발행자, 서명, 타임스탬프, 앱 파일 검증이 실패하면 중단합니다. 지원하는 버전은 26.11.0.552입니다. 시각과 네트워크, 버전을 확인하세요.

- 새 프로필에는 우유 푸딩 컬러 이모지와 Pudding Symbols가 자동 적용됩니다. 수동 설치 시 `--no-emoji`를 지정하면 두 글꼴을 설치하지 않습니다. 기존 프로필을 삭제할 필요가 없습니다.
- 기본값은 KTN13, X11, OpenGL입니다. `kakaotalk-linux-launcher status`와 `kakaotalk-linux-launcher verify`로 상태를 확인합니다.
- 웹 링크를 처음 열 때 브라우저를 선택합니다. `kakaotalk-linux-launcher browser`로 다시 선택합니다.
- 그래픽 문제 시 정상 종료 후 `kakaotalk-linux-launcher run --safe-graphics`로 한 번 시험합니다.
- XDG 데이터·설정·캐시·상태 경로 아래의 kakaotalk-linux-launcher 폴더는 개인용입니다. 패키지를 제거해도 프로필을 삭제하지 않습니다.

## 선택 사항으로 기존 모양의 아이콘 적용

GNOME Wayland의 XWayland에서 기본 프로필을 설치하고 카카오톡을 정상 종료한 상태에서 진행합니다. [카카오의 아이콘](https://t1.kakaocdn.net/kakaocorp/kakaocorp/admin/section/service-all/6d504ef7019e00001.png)을 직접 받은 경우에만 사용합니다. 이미지 파일을 재배포하지 마세요. 소스 루트에서 Pillow가 설치된 Python으로 실행합니다. 아래 예시의 PNG 경로를 받은 파일로 바꿉니다.

```bash
python3 -IB tools/classic_icon.py /path/to/icon.png
kakaotalk-linux-launcher prepare --runtime 12.0-rc2-ktn17-test
kakaotalk-linux-launcher prepare --runtime 12.0-rc2-ktn17-classic
kakaotalk-linux-launcher prefer-response
kakaotalk-linux-launcher icon-sync
```

공식 아이콘과 픽셀 지문이 일치할 때만 전용 폴더에 저장됩니다. 다음 실행부터 KTN17과 Qt basic을 사용합니다. 이 설정은 포커스 복귀와 팝업 표시도 변경합니다. 원래 런타임으로 복구하려면 정상 종료 후 `kakaotalk-linux-launcher prefer-ktn13`을 사용합니다. 독 아이콘은 별도 설정입니다. 원본 모양으로 되돌리려면 위 도구가 만든 PNG와 RGBA 두 파일만 icons 밖의 개인 폴더로 옮긴 뒤 `kakaotalk-linux-launcher icon-sync`를 다시 실행합니다.
