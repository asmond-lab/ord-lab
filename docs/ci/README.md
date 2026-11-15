# GitHub Actions (테스트 · 학습)

이 폴더에는 워크플로 두 개가 있습니다.

| 파일 | 하는 일 | 어디서 도나 |
|---|---|---|
| `github-actions-ci.yml` | `cargo test --workspace --locked --no-fail-fast` | GitHub 호스팅 러너 (`ubuntu-latest`) |
| `github-actions-train.yml` | `cargo run --release -p or-ordr-cli -- train ...` + 결과 아티팩트 | 지우 님 PC의 **self-hosted 러너** |

둘 다 **Rust만** 실행합니다(`cargo test`, `cargo run`). Python·pytest 단계는 없습니다.

## 왜 `.github/workflows/`가 아니라 여기에 있나

이 저장소에 푸시하는 GitHub App에 `workflows` 권한이 없어서, GitHub이 워크플로 파일 생성·수정을
거부합니다:

```
! [remote rejected] feat/improve-learner-and-ci -> feat/improve-learner-and-ci
  (refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml`
   without `workflows` permission)
```

그래서 워크플로는 여기(`docs/ci/`)에 두고, `.github/workflows/`로 옮기는 일만 지우 님이 한 번 해
주시면 됩니다. (웹 UI에서 새 파일로 붙여넣어도 됩니다. 그 경우엔 지우 님 계정으로 커밋되는 것이라
권한 문제가 없습니다.)

## 1) 테스트 워크플로 켜기

```powershell
cd <ord-lab 경로>
New-Item -ItemType Directory -Force .github\workflows | Out-Null
Copy-Item docs\ci\github-actions-ci.yml .github\workflows\ci.yml
git add .github/workflows/ci.yml
git commit -m "Run the workspace test suite in CI"
git push
```

푸시하면 `Actions` 탭에 `CI` 실행이 뜨고, `cargo test --workspace`가 돌아갑니다. 맵 언팩
(`waves/ordr-2331-rules/unpack`)이 저장소에 들어 있으니 인용 검사 테스트도 건너뛰지 않습니다.

## 2) 지우 님 PC를 러너로 등록하기 (학습용)

학습은 PC 성능을 다 써야 해서 GitHub 러너가 아니라 지우 님 PC에서 돌립니다. 순서는 이렇습니다.

**가. 러너 등록** — 저장소 → `Settings` → `Actions` → `Runners` → `New self-hosted runner` →
`Windows` / `x64`. 그 페이지가 지우 님 저장소 전용 **토큰이 들어간 명령**을 보여줍니다. 버전
번호(`v2.xxx.x`)와 토큰은 페이지에 있는 값을 그대로 쓰세요.

```powershell
# 1. 내려받아 풀기 (URL은 위 페이지에 있는 것을 그대로)
$ErrorActionPreference = "Stop"
Invoke-WebRequest -Uri "https://github.com/actions/runner/releases/download/v<버전>/actions-runner-win-x64-<버전>.zip" -OutFile "$env:TEMP\actions-runner.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::ExtractToDirectory("$env:TEMP\actions-runner.zip", "$env:USERPROFILE\actions-runner")
cd "$env:USERPROFILE\actions-runner"

# 2. 저장소와 연결 (--token은 페이지에 있는 값)
.\config.cmd --url https://github.com/asmond-lab/ord-lab --token <페이지의 토큰>

# 3. 서비스로 설치해서 PC가 켜져 있으면 항상 대기하게 (관리자 PowerShell에서)
.\svc.cmd install
.\svc.cmd start
```

> `config.cmd`가 묻는 러너 이름·라벨은 기본값(라벨 `self-hosted`, `Windows`, `X64`)으로 두면
> 됩니다. `github-actions-train.yml`의 `runs-on: [self-hosted, Windows, X64]`가 그 라벨을 봅니다.

**나. 학습에 필요한 것 확인** (러너로 쓸 PC에 이미 있어야 합니다):

```powershell
rustc --version     # rust-toolchain.toml이 1.93.1을 지정합니다. 없으면 rustup이 자동으로 받습니다.
cargo --version
```

Rust가 없다면 <https://rustup.rs> 설치 후 `rustup show`로 확인하세요. Windows MSVC 타깃
(`x86_64-pc-windows-msvc`)을 쓰므로 Visual Studio Build Tools가 필요할 수 있습니다.

**다. 학습 워크플로 켜기**:

```powershell
Copy-Item docs\ci\github-actions-train.yml .github\workflows\train.yml
git add .github/workflows/train.yml
git commit -m "Run training on a self-hosted Windows runner"
git push
```

## 3) 학습 돌리기

`Actions` → `Train` → `Run workflow`에서 값을 넣고 실행합니다.

| 입력 | 기본값 | 뜻 |
|---|---|---|
| `difficulty` | `easy` | `easy`/`normal`/`hard`/`hell`/`god`/`nightmare` |
| `algorithm` | `cem` | `cem`(0 정책에서도 학습됨) 또는 `reinforce` |
| `generations` | `20` | CEM 세대 수 |
| `episodes` | `20` | 패스당 학습 에피소드 수 |
| `threads` | `16` | 롤아웃 스레드 |
| `seed_start` | `2000` | 학습 시드 시작 (학습 대역 2000..=2999 밖이면 거부됩니다) |
| `passes` | `3` | `reinforce`의 패스 수 |
| `cem_population` / `cem_episodes` / `cem_sigma` | `8` / `8` / `0.1` | CEM 탐색 폭 |
| `evaluate_holdout` | `false` | 켜면 학습 후 홀드아웃 `3000..=3019`를 `argmax`로 1회 평가 |

실제로 실행되는 명령은 이 꼴입니다 (워크플로가 같은 인자를 그대로 넘깁니다):

```
cargo run --release --locked -p or-ordr-cli -- train ^
  --difficulty easy --algorithm cem --generations 20 --episodes 20 --threads 16 ^
  --seed-start 2000 --passes 3 --cem-population 8 --cem-episodes 8 --cem-sigma 0.1 ^
  --out target/train/<run id>/policy.json
```

`train`은 `--out`이 필수입니다(체크포인트 JSON). `eval`도 `--out`에 JSONL 로그를 씁니다.

## 4) 결과 받기

실행이 끝나면 그 실행 페이지 아래 `Artifacts`에 `train-run-<run id>`가 붙습니다. 안에는:

- `policy.json` — 학습된 체크포인트
- `train.log` — 세대별 `generation N: best=... mean=... elite=... sigma=...` 전문
- (홀드아웃을 켠 경우) `holdout.jsonl`, `eval.log`

로그는 실행 페이지 `Summary`에도 마지막 60줄이 붙습니다. 아티팩트는 30일 보관됩니다.

받은 체크포인트로 이어서 할 때는 러너 PC에서:

```powershell
cd <ord-lab>\rust
cargo run --release -p or-ordr-cli -- eval --difficulty easy --seed-start 3000 --episodes 20 `
  --threads 16 --selection argmax --policy target\train\<run id>\policy.json --out holdout.jsonl
```

## 지켜야 할 선 (학습 계약)

워크플로는 인자만 넘기고 계약은 코드가 강제합니다. 그래도 실행 전에 알고 계셔야 할 것:

- **시드 대역**: 학습 `2000..=2999`, 선택 `4000..=4019`, 홀드아웃 `3000..=3019`. `seed_start`를
  홀드아웃이나 오염 대역에 두면 `train`이 거부합니다.
- **홀드아웃은 승급 판정 1회용**입니다. 같은 판정을 위해 반복 평가하지 마세요. 그래서
  `evaluate_holdout`은 기본이 꺼짐입니다.
- **보상은 승/패뿐**(±1, 시간초과 0)이고, 초기 정책은 0입니다. 워크플로가 이걸 바꾸는 인자를
  넘기지 않습니다(그런 인자 자체가 없습니다).
- **패밀리 게이트**가 비어 있지 않은 난이도는 학습이 거부됩니다. 거부되면 게이트를 느슨하게
  고치는 대신, 무엇이 빠졌는지 확인해야 합니다(현재 쉬움 게이트: `["advance", "story_portal", "trait"]`).
