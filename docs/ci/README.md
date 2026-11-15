# GitHub Actions (테스트 · 학습)

| 경로 | 하는 일 | 도는 곳 |
|---|---|---|
| `.github/workflows/ci.yml` | `cargo test --workspace --locked --no-fail-fast` | GitHub 호스팅 러너 (`ubuntu-latest`) |
| `.github/workflows/train.yml` | `or-ordr-cli train` (+ 홀드아웃 `eval`) → 아티팩트 | 지우 님 PC의 **self-hosted 러너** |
| `docs/ci/github-actions-train.yml` | 위 학습 워크플로의 **권장판** (아래 2절에서 교체) | — |

둘 다 **Rust만** 실행합니다(`cargo test`, `cargo build`, `cargo run`). Python·pytest 단계는 없습니다.

## 0) 먼저 읽을 것: `train.yml`을 권장판으로 바꿔 주세요

저장소에 들어 있는 `train.yml`은 학습을 돌리긴 하지만 세 가지가 걸립니다. `docs/ci/github-actions-train.yml`이
그걸 고친 판본입니다.

1. **홀드아웃을 매 실행마다 평가합니다.** `eval --seed-start 3000`은 승급 판정용 대역
   (`3000..=3019`)입니다. 학습 계약은 이 대역을 **승급 판정 1회에만** 쓰라고 정해 두었는데, 매 학습
   실행마다 돌리면 판정과 무관한 실행들이 대역을 계속 소비합니다. 권장판은 `evaluate_holdout`
   입력(기본 **꺼짐**)으로 바꿔 이 평가를 선택으로 만듭니다.
2. **매일 새벽 3시(KST) 스케줄 실행이 있습니다.** 위 평가와 겹치면 자는 동안 홀드아웃이 소비되고,
   PC가 몇 시간씩 학습에 묶입니다. 권장판에는 스케줄이 없습니다(손으로 실행만).
3. **`runs-on`에 `ord-lab` 라벨이 필요합니다.** 러너를 기본 라벨로 등록하면 잡히지 않습니다. 권장판은
   기본 라벨(`self-hosted`, `Windows`, `X64`)만 봅니다.

교체는 한 줄입니다(워크플로 파일은 이 저장소에 푸시하는 GitHub App이 쓸 수 없어서, 지우 님 계정으로
한 번 해 주셔야 합니다):

```powershell
cd <ord-lab 경로>
Copy-Item docs\ci\github-actions-train.yml .github\workflows\train.yml -Force
git add .github/workflows/train.yml
git commit -m "Scope the train workflow to a manual run and an opt-in holdout evaluation"
git push
```

웹 UI로 하셔도 됩니다: `.github/workflows/train.yml`을 열고 `docs/ci/github-actions-train.yml`
내용을 그대로 붙여넣은 뒤 커밋. (교체 전에 스케줄이 먼저 돌지 않게 하려면, 교체 전까지
`Actions` → `Train` → `...` → `Disable workflow`로 꺼 두시면 됩니다.)

> 왜 `docs/ci/`에 사본을 두나: 이 저장소에 푸시하는 GitHub App에 `workflows` 권한이 없어
> `.github/workflows/` 아래 파일은 App이 만들거나 고칠 수 없습니다:
>
> ```
> ! [remote rejected] ... (refusing to allow a GitHub App to create or update workflow
>   `.github/workflows/train.yml` without `workflows` permission)
> ```
>
> 그래서 워크플로 내용은 `docs/ci/`에 두고, `.github/workflows/`로 옮기는 한 줄만 지우 님 계정으로
> 실행합니다. 아니면 <https://github.com/apps/pickle/installations/new>에서 **Workflows** 권한을 주면
> 다음부터는 이 단계가 필요 없습니다.

## 1) 지우 님 PC를 러너로 등록하기 (학습용)

학습은 PC 성능을 다 써야 해서 GitHub 러너가 아니라 지우 님 PC에서 돌립니다.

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

# 3. PC가 켜져 있으면 항상 대기하도록 서비스로 설치 (관리자 PowerShell)
.\svc.cmd install
.\svc.cmd start
```

`config.cmd`가 묻는 러너 이름·라벨은 **기본값 그대로** 두면 됩니다. 권장판 `train.yml`의
`runs-on: [self-hosted, Windows, X64]`는 모든 self-hosted 러너가 갖는 기본 라벨입니다. (라벨을 더
넣어도 무방합니다.)

**나. 학습에 필요한 것** (러너로 쓸 PC에 이미 있어야 합니다):

```powershell
rustc --version     # rust-toolchain.toml이 1.93.1을 지정합니다. 없으면 rustup이 자동으로 받습니다.
cargo --version
```

Rust가 없다면 <https://rustup.rs> 설치 후 확인하세요. Windows MSVC 타깃
(`x86_64-pc-windows-msvc`)을 쓰므로 Visual Studio Build Tools가 필요할 수 있습니다.

## 2) 학습 돌리기

`Actions` → `Train` → `Run workflow`에서 값을 넣고 실행합니다(권장판 기준).

| 입력 | 기본값 | 뜻 |
|---|---|---|
| `difficulty` | `easy` | `easy`/`normal`/`hard`/`hell`/`god`/`nightmare` |
| `algorithm` | `cem` | `cem`(0 정책에서도 학습됨) 또는 `reinforce` |
| `generations` | `20` | CEM 세대 수 |
| `episodes` | `20` | 패스당 학습 에피소드 수 |
| `threads` | `16` | 롤아웃 스레드 |
| `seed_start` | `2000` | 학습 시드 시작 (학습 대역 2000..=2999 밖이면 CLI가 거부) |
| `passes` | `3` | `reinforce`의 패스 수 |
| `cem_population` / `cem_episodes` / `cem_sigma` | `8` / `8` / `0.1` | CEM 탐색 폭 |
| `evaluate_holdout` | `false` | 켜면 학습 후 홀드아웃 `3000..=3019`를 `argmax`로 1회 평가 |
| `prior_log` | (빈 값) | 상위 난이도 승급 근거 로그(JSONL) 경로 |

실제로 실행되는 명령은 이 꼴입니다:

```
target\release\or-ordr-cli.exe train --difficulty easy --algorithm cem --generations 20 ^
  --episodes 20 --threads 16 --seed-start 2000 --passes 3 --cem-population 8 --cem-episodes 8 ^
  --cem-sigma 0.1 --out target\train\<run id>\policy.json
```

`train`은 `--out`이 필수입니다(체크포인트 JSON). 홀드아웃을 켜면 이어서:

```
target\release\or-ordr-cli.exe eval --difficulty easy --seed-start 3000 --episodes 20 ^
  --threads 16 --selection argmax --policy target\train\<run id>\policy.json ^
  --out target\train\<run id>\holdout.jsonl
```

## 3) 결과 받기

실행이 끝나면 그 실행 페이지 아래 `Artifacts`에 `train-<difficulty>-<run id>`가 붙습니다. 안에는:

- `policy.json` — 학습된 체크포인트
- `train.log` — 세대별 `generation N: best=... mean=... elite=... sigma=...` 전문
- (홀드아웃을 켠 경우) `holdout.jsonl`, `eval.log`

로그 마지막 60줄은 실행 페이지 `Summary`에도 붙습니다. 아티팩트는 30일 보관됩니다.

받은 체크포인트로 계속할 때는 러너 PC에서:

```powershell
cd <ord-lab>\rust
cargo run --release -p or-ordr-cli -- eval --difficulty easy --seed-start 4000 --episodes 20 `
  --threads 16 --selection argmax --policy target\train\<run id>\policy.json --out selection.jsonl
```

(`4000..=4019`는 체크포인트 고르기용 대역입니다. 홀드아웃 `3000..=3019`는 승급 판정에만 씁니다.)

## 지켜야 할 선 (학습 계약)

워크플로는 인자만 넘기고 계약은 코드가 강제합니다. 그래도 실행 전에 알고 계셔야 할 것:

- **시드 대역**: 학습 `2000..=2999`, 선택 `4000..=4019`, 홀드아웃 `3000..=3019`. `seed_start`를
  홀드아웃이나 오염 대역에 두면 `train`이 거부합니다.
- **홀드아웃은 승급 판정 1회용**입니다. 그래서 권장판은 `evaluate_holdout` 기본 꺼짐, 스케줄 없음
  입니다.
- **보상은 승/패뿐**(±1, 시간초과 0), 초기 정책은 0입니다. 워크플로가 이걸 바꾸는 인자를 넘기지
  않습니다(그런 인자 자체가 없습니다).
- **패밀리 게이트**가 비어 있지 않은 난이도는 학습이 거부됩니다. 거부되면 게이트를 느슨하게 고치는
  대신 무엇이 빠졌는지 확인해야 합니다(현재 쉬움 게이트: `["advance", "story_portal", "trait"]`).
- **승급 순서**: 상위 난이도는 하위 난이도의 홀드아웃 통과 로그가 있어야 합니다(`prior_log`).
