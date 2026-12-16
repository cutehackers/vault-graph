<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/logo-light.svg">
    <img alt="vault-graph" src="docs/assets/logo-light.svg" width="440">
  </picture>
</p>

<p align="center">
  <a href="README.md">English</a> | 한국어
</p>

<p align="center">
  <strong>코딩 에이전트를 위한 결정론적 지식 그래프 · 가드레일 엔진.</strong><br>
  엔진 내부 AI 호출 없이 밀리초 단위로 금지 명령을 실행 전에 막고, 파일·테스트를 열 때 설계 약속을 자동 전달하며, 코드가 스펙을 지키는지 정적으로 검증합니다.
</p>

---

## 동작 구조

<p align="center">
  <img alt="vault-graph 동작 구조" src="docs/assets/overview-kr.svg" width="100%">
</p>

- **엔진 내 모델 호출 0회**: 코딩 에이전트가 `vg_propose`로 구조화된 지식을 제안하면, `vg`는 원문 인용 확인·스키마 검사·사전 추론·인덱스 컴파일을 모두 결정론적으로 수행합니다.
- **막는 것은 승인된 규칙뿐**: 사실과 스펙은 정보를 줄 뿐 도구 호출을 막지 않습니다. 에이전트가 제안한 규칙도 사람이 승인하기 전까지는 차단하지 않습니다.
- **Git 친화적 텍스트 원본**: `.vg/ontology/`(`frame.toml`, `*.jsonl`, `intent/*.json`)에 사람이 읽을 수 있는 텍스트로 저장되며, 빠른 조회용 4구역 바이너리 캐시(`.vg/cache/graph.idx`)는 언제든 지우고 다시 만들 수 있습니다.

## 어디에 쓰는 도구인가요?

**`CLAUDE.md`**, **`CodeGraph`**, **`Graphify`** 같은 도구들은 이미 시장에서 검증된 훌륭한 해법입니다. `CodeGraph`는 빠른 심볼 기반 코드 탐색과 토큰 절감에 강하고, `Graphify`는 코드와 문서를 엮어 풍부한 맥락 지도를 만드는 데 강합니다.

**`vault-graph`는 이들과 상호 보완적인 영역인 “결정론적 실행 통제와 고속 정적 검증”에 집중합니다.** 비정형 지식 추출은 코딩 에이전트에게 맡기고, 사람이 승인한 지식만 순수 Rust 바이너리 인덱스로 컴파일해 같은 입력에 언제나 같은 판정을 밀리초 단위로 내려줍니다.

| 초점 | `CLAUDE.md` / 규칙 파일 | `CodeGraph` | `Graphify` | **`vault-graph (vg)`** |
| --- | --- | --- | --- | --- |
| **핵심 강점** | 설정 없는 프롬프트 가이드 | 빠른 AST 코드 탐색 · 토큰 절감 | 코드 + 문서 맥락 그래프 탐색 | **결정론적 규칙 차단 · 스펙 정적 검증** |
| **엔진 내 LLM 호출** | 없음 | 없음 | 문서·의미 그래프 생성 시 호출 | **0회** (추출은 코딩 에이전트에 위임) |
| **실행 전 명령 차단** | 프롬프트 지시 | — | — | **Bash AST + 타입·관계 규칙 차단 (~2.8 ms)** |
| **맥락 전달 방식** | 프롬프트와 함께 로드 | 에이전트가 MCP 호출 | MCP / 생성 리포트 조회 | **파일·테스트 열 때 훅으로 자동 주입 (~3.6 ms)** |
| **사람 승인 게이트** | 수동 텍스트 편집 | 결정론적 AST | `EXTRACTED` / `INFERRED` 그래프 | **원문 인용 검증 · 승인 전엔 차단 불가** |
| **코드-스펙 일치 검증** | — | 호출·영향도 탐색 | 구조 그래프 질의 | **`vg verify` / `pre-push` (AST, 선택 `.scip`, JUnit, 드리프트)** |
| **팀 협업 방식** | 마크다운 diff | 로컬 인덱스 | 생성 산출물 | **Git 텍스트 원본(`.vg/ontology/`) + `vg diff` PR 리뷰** |

단독으로 써도 좋고, 코드 탐색 도구와 함께 써도 좋습니다. 탐색 도구가 에이전트에게 *“코드가 현재 어떻게 되어 있는지”*를 알려준다면, `vg`는 *“팀이 정한 규칙과 설계 약속을 실제로 지키고 있는지”*를 밀리초 단위로 검증하고 지켜줍니다.

## 설치

아래 한 줄로 `vg` 단일 바이너리(CLI + 내장 MCP 서버)를 `~/.local/bin/vg`에 설치합니다.

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

- **Apple Silicon Mac**: 최신 `engine-v*` 릴리즈 바이너리를 내려받아 SHA-256 검증 후 설치합니다.
- **Linux · Intel Mac · 프리릴리즈** (또는 `VG_FROM_SOURCE=1`): 같은 명령이 자동으로 `cargo` 소스 빌드·설치까지 완료합니다.
- 업데이트할 때도 같은 명령을 다시 실행하면 됩니다(로컬 클론에서는 `cd engine && cargo xtask install`).

## 설정

### 1. 프로젝트 연결

`vg`를 쓰고 싶은 프로젝트 루트에서 `vg setup`을 실행합니다(Claude Code는 기본 연결됩니다).

```sh
vg setup                        # Claude Code 연결 (기본, Solo 모드 — git status 깨끗하게 유지)
vg setup --cursor               # Claude Code + Cursor 함께 연결
vg setup --codex                # Claude Code + Codex CLI 함께 연결
vg setup --claude --git-hooks   # 옵션 조합 예시 (Claude Code + push 전 자동 `vg verify` 훅)
vg setup --cursor --git-hooks   # 옵션 조합 예시 (Claude Code + Cursor + pre-push 훅)
```

팀과 규칙·스펙을 공유할 준비가 되면 `vg share`를 실행하고 `.vg/`, `.claude/settings.json`, `.mcp.json`을 커밋하세요.

### 2. MCP 허용 및 첫 규칙 등록

프로젝트에서 코딩 에이전트를 열고 `vg` MCP 서버를 허용합니다. 그다음 기존 문서와 코드 분석을 위임하거나:

```text
이 프로젝트의 문서와 코드를 분석해서 vg 초기 온톨로지(개체, 타입, 관계 규칙)와 팀 규칙을 제안해 줘.
```

평소 말로 규칙을 바로 선언합니다.

```text
팀 규칙: main 브랜치에 force push 하지 않는다. 대신 pull request를 연다.
```

- **직접 말한 규칙**은 즉시 적용됩니다.
- **에이전트 제안**은 코딩 흐름을 끊지 않고 큐에 쌓입니다(턴 종료 시 1줄 요약만 표시 → PR 전 일괄 리뷰).

### 3. 자주 쓰는 명령

```sh
vg review open           # 브라우저 편집 뷰어 (중첩 스키마·사실·새 연결 그룹 일괄 정리·되돌리기)
vg verify                # 규칙·스펙·금지 의존성을 코드와 대조해 정적 검증
vg why path/to/file:12   # 특정 파일이나 줄에 연결된 불변식·결정·사실 조회
vg doctor                # 바이너리·훅·MCP·온톨로지 상태 진단
```

## 문서

엔진 문서는 영어로 씁니다.

| 문서 | 읽는 사람 |
| --- | --- |
| [docs/guide/index.html](docs/guide/index.html) | 실전 개발 여정 · 4단계 인터랙티브 시각화 가이드 (오프라인 HTML) |
| [engine/docs/team.md](engine/docs/team.md) | `vg`를 쓰는 저장소에서 일하는 팀원 |
| [engine/docs/adopting.md](engine/docs/adopting.md) | 저장소에 `vg`를 도입하고 온톨로지·규칙을 관리하는 사람 |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | 엔진 아키텍처와 동작 원리 |
| [engine/docs/decisions/](engine/docs/decisions/) | 아키텍처 결정 기록 (ADR) |
| [engine/docs/verification.md](engine/docs/verification.md) | 실측 지연 시간과 검증 기록 |
| [docs/PUBLISH.md](docs/PUBLISH.md) | 릴리즈 절차 |

## 개발

엔진은 `engine/`에 있는 Rust workspace입니다.

```sh
cd engine
cargo xtask ci        # 전체 CI 검사 실행
cargo xtask install   # release 바이너리 빌드 및 설치
```

## 라이선스

[LICENSE](LICENSE)
