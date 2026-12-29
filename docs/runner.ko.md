# 상시 가동 기기에서 실행하기

[English](runner.md) · [덮개 닫힘과 잠자기](README.ko.md#잠자기와-종료)

MacBook 덮개를 닫으면 macOS가 앱을 계속 멈추는 환경에서 선택할 수 있는 방법입니다. 사용자가 관리하는 상시 가동 기기에서 Watcher가 직접 한도를 조회하고 전송합니다. 화면을 사용할 수 있는 두 번째 Mac이라면 데스크톱 앱을 설치해도 됩니다.

**한 계정의 자동 전송은 한 기기에서만 켜세요.** MacBook에서는 자동 전송을 먼저 끕니다. 기기별로 기록을 따로 저장하므로 두 곳에서 전송하면 중복될 수 있습니다. CLI 로그인은 전송할 기기에서 직접 합니다. MacBook의 인증 파일을 복사하거나 외부에 포트를 열지 않습니다.

## Linux 또는 macOS에서 실행 준비

1. 일반 사용자 계정으로 Rust(1.93으로 검증), C 컴파일러와 필요한 CLI를 설치하세요. 이 기기에서 CLI 구독 계정에 로그인하고 한도를 확인하세요. 이 실행 모드는 절전 설정이나 깨우기 예약을 다루지 않으므로 기기를 켜 두고 인터넷 연결을 유지해야 합니다.
2. 아래와 같이 빌드하고 새 전용 폴더를 만드세요. 해당 버전의 소스를 이미 받았다면 처음 두 줄은 생략하세요.

```sh
git clone --branch v1.1.0-beta.1 --depth 1 https://github.com/hobbychive/Watcher.git
cd Watcher
cargo build --release --locked --no-default-features --manifest-path src-tauri/Cargo.toml
bin="$PWD/src-tauri/target/release/watcher"
dir="$HOME/.watcher-runner"
"$bin" init "$dir"
```

3. 로컬 편집기로 `$dir/runner.json`을 열어 설정하세요. 처음에는 양쪽 모두 꺼져 있습니다. 아래 예시는 Codex 5시간 한도만 감시합니다. 주간 한도만 있는 계정이라면 `fiveHour`를 false, `weekly`를 true로 변경하세요. Claude Code를 감시하려면 `claude.monitor`를 true로 바꾸고 `claude.weekly`는 false로 유지하세요.

```json
{
  "interval": 300,
  "claude": { "monitor": false, "weekly": false },
  "codex": {
    "monitor": true,
    "autoSend": false,
    "fiveHour": true,
    "weekly": false,
    "message": "Reply with OK."
  }
}
```

4. 설정을 적용하고 조회해 보세요. `check`는 메시지를 보내지 않습니다. Claude가 폴더 신뢰를 요청한다면 `$dir/usage-workspace`가 비어 있는지 직접 확인하고, 신뢰할 때만 `"$bin" connect-claude "$dir"`를 실행한 후 다시 조회하세요.

```sh
chmod 600 "$dir/runner.json"
"$bin" configure "$dir"
"$bin" check "$dir"
```

5. 자동 전송을 사용하려면 선택한 서비스에서 `autoSend`를 true로 바꾸고 `message`에 문구를 저장하세요. 메시지와 응답은 구독 사용량을 소모합니다. 100% 소진된 경우에만 보내려면 `exhaustedOnly`도 true로 바꾸세요. 아래 명령으로 변경사항을 적용한 뒤 실행하세요.

```sh
"$bin" configure "$dir"
"$bin" run "$dir"
```

첫 조회가 기준이 됩니다. 계속 유지되는 터미널 세션이나 평소 사용하는 사용자 서비스 관리자에서 같은 홈 디렉터리와 CLI 경로로 실행해 두세요. 재시작할 때는 `run`만 실행합니다. 매번 `configure`를 자동 실행하면 계정 변경으로 꺼진 자동 전송이 다시 켜질 수 있습니다.

## 관리 및 정리

- 이 실행 모드는 문구를 반복해서 사용합니다. 한 번만 전송하고 저장 문구를 삭제하려면 데스크톱 앱을 사용하세요.
- 실행을 중지한 상태에서 `"$bin" history "$dir"`로 활동을 확인하거나 `"$bin" clear-history "$dir"`로 표시 기록만 지울 수 있습니다. 중복 방지 기록은 유지됩니다. 성공 기록은 `recordSuccess`를 true로 설정한 경우에만 남깁니다.
- 설정 파일과 SQLite 데이터베이스에 문구가 평문으로 저장됩니다. 비밀 정보는 입력하지 말고 전용 폴더를 저장소에 올리거나 동기화하지 마세요. 전송 도중에는 종료를 피하세요. 중단 후 다시 실행하면 임시 파일의 소유권을 확인하며, 결과가 불확실한 전송은 반복하지 않습니다.
- 설정 변경은 실행을 멈추고 편집한 뒤 직접 `configure`를 실행해야 적용됩니다. 재시작할 때 같은 폴더를 계속 사용하세요. 한 폴더에서 두 프로세스가 동시에 전송할 수 없도록 잠금을 사용합니다.
