# vault-graph

[English](README.md) | 한국어

`vg`는 프로젝트의 온톨로지(개체, 타입, 관계 규칙, 사실), 규칙, 설계 스펙을 하나의 결정론적 지식 그래프로 보관하고 코딩 에이전트(Claude Code, Codex CLI, Cursor)에 연결합니다. 규칙을 어기는 도구 호출은 실행 전에 차단하고, 프롬프트나 파일·테스트 열기 시점에 필요한 규칙·사실·스펙 약속을 적시에 전달하며, 코드가 스펙을 지키는지 정적으로 검증합니다.

- **엔진 내 모델 호출 0회.** 비정형 추출과 제안은 코딩 에이전트에게 위임하고, `vg`는 기계적 검증·사전 추론·실시간 검사만 결정론적으로 수행합니다(도구 호출당 약 5ms).
- **막는 것은 규칙뿐입니다.** 사실과 스펙은 정보를 줄 뿐 차단하지 않습니다. 에이전트가 제안한 항목은 사람이 승인하기 전까지 아무것도 막지 않습니다.
- **Git 친화적 텍스트 원본.** 규칙, 개체, 사실, 스키마, 스펙이 `.vg/ontology/`(`frame.toml`, `*.jsonl`, `intent/*.json`)에 저장되어 코드처럼 리뷰하고 병합합니다.

## 원샷 설치 (컴퓨터당 1회)

아래 한 줄로 `vg` 단일 바이너리(CLI + 내장 MCP 서버)를 `~/.local/bin/vg`에 설치합니다:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

- **Apple Silicon Mac**: 최신 `engine-v*` 릴리즈 바이너리를 내려받아 SHA-256 검증 후 설치합니다.
- **Linux · Intel Mac · 프리릴리즈** (또는 `VG_FROM_SOURCE=1`): 같은 명령이 자동으로 `cargo` 소스 빌드·설치까지 한 번에 완료합니다.
- 업데이트할 때도 같은 명령을 다시 실행하면 됩니다(로컬 클론에서는 `cd engine && cargo xtask install`).

## 5분 만에 시작하기

### 1. 프로젝트 연결 (프로젝트마다 1회)

`vg`를 쓰고 싶은 프로젝트 루트에서 `vg setup`을 실행합니다(Claude Code가 기본 연결되므로 `--claude` 옵션은 필요 없습니다):

```sh
vg setup                         # Claude Code 연결 (기본, 개인 Solo 모드)
vg setup --cursor                # Claude Code + Cursor 함께 연결
vg setup --codex                 # Claude Code + Codex CLI 함께 연결
vg setup --git-hooks             # push 전 자동 `vg verify` 훅(pre-push)도 함께 설치
```

처음에는 **Solo 모드**로 동작해 개인 파일만 만들고 `git status`를 깨끗하게 유지합니다. 팀과 공유할 준비가 되면 `vg share`를 실행하고 `.vg/`, `.claude/settings.json`, `.mcp.json`을 커밋하세요.

### 2. `vg` MCP 서버 허용

프로젝트 폴더에서 Claude Code(또는 Cursor / Codex CLI)를 열고, 처음 뜨는 `vg` MCP 서버 허용 확인을 수락합니다.

### 3. 온톨로지·규칙·스펙 등록

에이전트에게 기존 문서와 코드 분석을 위임해 초기 온톨로지와 팀 규칙을 제안받습니다:

```text
이 프로젝트의 문서와 코드를 분석해서 vg 초기 온톨로지(개체, 타입, 관계 규칙)와 팀 규칙을 제안해 줘.
```

또는 평소 말로 규칙을 바로 등록합니다:

```text
팀 규칙: main 브랜치에 force push 하지 않는다. 대신 pull request를 연다.
```

- **직접 말한 규칙**은 즉시 적용됩니다.
- **에이전트 제안**은 코딩 흐름을 끊지 않고 큐에 쌓입니다(턴 종료 시 비차단 1줄 요약 배너 표시 → PR 전 `vg review open` 또는 `vg review`에서 한 번에 승인·정리).
- 이후 금지된 명령은 실행 전에 차단되며, 코드나 테스트 파일을 열 때 관련된 규칙·사실·불변식·수용 기준이 자동으로 전달됩니다.

### 4. 언제든 열람·리뷰·검증하기

```sh
vg review open           # 브라우저 편집 뷰어 열기 (중첩 스키마·사실·새 연결 그룹 일괄 정리·되돌리기)
vg view --open           # 읽기 전용 단일 HTML 그래프 뷰어 열기
vg verify                # 규칙·온톨로지·스펙을 코드와 대조해 검증
vg why path/to/file:12   # 특정 파일이나 줄에 연결된 불변식·결정·사실 조회
vg doctor                # 설치·규칙·훅·MCP 설정 진단
```

## 문서

엔진 문서는 영어로 씁니다.

| 문서 | 읽는 사람 |
| --- | --- |
| [docs/guide/index.html](docs/guide/index.html) | 실전 개발 여정 · 4단계 인터랙티브 시각화 가이드 (오프라인 HTML) |
| [engine/docs/team.md](engine/docs/team.md) | `vg`를 쓰는 저장소에서 일하는 팀원 |
| [engine/docs/adopting.md](engine/docs/adopting.md) | 저장소에 `vg`를 도입하고 온톨로지와 규칙을 관리하는 사람 |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | 엔진 아키텍처와 동작 원리 |
| [engine/docs/decisions/](engine/docs/decisions/) | 결정마다 이유와 택하지 않은 대안 |
| [engine/docs/backlogs/](engine/docs/backlogs/) | 정했지만 아직 만들지 않은 것 |
| [engine/docs/verification.md](engine/docs/verification.md) | 실측 지연 시간과 실제 세션 검증 기록 |
| [docs/PUBLISH.md](docs/PUBLISH.md) | 릴리즈 절차 |

## 개발

엔진은 `engine/`에 있는 Rust workspace입니다.

```sh
cd engine
cargo xtask ci
```

`cargo xtask ci`는 CI가 돌리는 검사를 모두 실행합니다. `cargo xtask install`은 release 바이너리를 빌드해 설치합니다.

## Python 패키지

`packages/`에는 따로 쓸 수 있는 Python 패키지 6개가 있습니다. 엔진은 이 패키지들을 쓰지 않습니다. 패키지마다 README와 테스트가 있습니다.

| 패키지 | 하는 일 |
| --- | --- |
| [ontology-extraction](packages/ontology-extraction/) | `onto` 도구. 로컬 모델로 문서에서 용어와 관계를 뽑습니다 |
| [graph-search](packages/graph-search/) | 호출하는 쪽이 준 방향 그래프를 정해진 범위 안에서 탐색합니다 |
| [graph-document](packages/graph-document/) | 파싱된 문서에서 뽑은 사실을 SQLite 그래프로 보관하고 다시 만들 수 있습니다 |
| [text-embeddings](packages/text-embeddings/) | 텍스트 임베딩 인터페이스와 선택 설치하는 FastEmbed 구현 |
| [vector-search](packages/vector-search/) | 로컬 벡터 저장소. Chroma로 쓰고 SQLite로 읽습니다 |
| [vector-index](packages/vector-index/) | 준비된 텍스트 항목을 바뀐 만큼만 벡터 저장소에 색인합니다 |

다섯 개는 `packages/pyproject.toml`의 uv workspace를 함께 씁니다. `ontology-extraction`은 lock 파일을 따로 가집니다.

```sh
cd packages
uv sync --all-packages --all-extras
cd graph-search && uv run --no-sync pytest
```

## 이력

tag `v0.1.0`부터 `v0.8.2`까지는 엔진 이전에 이 저장소에 있던 Python 도구입니다. 그 코드는 위 패키지 6개만 남기고 지웠고, git 이력의 `v0.8.2`에 남아 있습니다. 엔진 release는 `engine-vX.Y.Z` tag를 씁니다.

## 라이선스

[LICENSE](LICENSE)
