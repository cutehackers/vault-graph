# vault-graph

[English](README.md) | 한국어

`vg`는 프로젝트의 규칙과 사실을 지식 그래프로 보관하고, Claude Code가 그것을 어기지 않는지 검사합니다. 규칙을 어기는 도구 호출은 실행되기 전에 막습니다. 프롬프트와 관련된 사실과 지난 결정은 Claude에게 건네줍니다.

- 검사할 때 모델을 부르지 않습니다. 같은 호출은 항상 같은 판정을 받고, 한 번에 약 0.005초가 걸립니다.
- 막는 것은 규칙뿐입니다. 모델이 뽑아낸 규칙은 사람이 승인하기 전까지 아무것도 막지 않습니다.
- 규칙은 `.vg/ontology/`에 있는 텍스트 파일입니다. 팀은 코드처럼 리뷰하고 merge합니다.

## 설치

Apple Silicon Mac에서 실행합니다.

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

스크립트는 가장 새로운 `engine-v` release를 내려받아 SHA-256을 확인하고 `vg`를 `~/.local/bin`에 설치합니다. 다시 실행하면 업데이트됩니다.

## 시작

저장소 맨 위 폴더에서 아래 명령을 실행합니다. 그다음 그 폴더에서 Claude Code를 시작하고 `vg` MCP 서버를 허용합니다.

```sh
vg setup
```

규칙을 평소 말로 알려 줍니다. 예: "팀 규칙: main에 force push 하지 않는다." Claude가 규칙을 기록하고, 그 뒤로 Claude Code는 그 명령을 거부합니다.

## 문서

엔진 문서는 영어로 씁니다.

| 문서 | 읽는 사람 |
| --- | --- |
| [engine/docs/team.md](engine/docs/team.md) | `vg`를 쓰는 저장소에서 일하는 팀원 |
| [engine/docs/adopting.md](engine/docs/adopting.md) | 저장소에 `vg`를 넣고 규칙을 관리하는 사람 |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | 엔진을 어떻게 만들었는지 |
| [engine/docs/decisions/](engine/docs/decisions/) | 결정마다 이유와 택하지 않은 대안 |
| [engine/docs/backlogs/](engine/docs/backlogs/) | 정했지만 아직 만들지 않은 것 |
| [engine/docs/verification.md](engine/docs/verification.md) | 잰 시간과 실제 세션에서 확인한 것 |
| [docs/PUBLISH.md](docs/PUBLISH.md) | release를 내는 방법 |

## 개발

엔진은 `engine/`에 있는 Rust workspace입니다.

```sh
cd engine
cargo xtask ci
```

`cargo xtask ci`는 CI가 돌리는 검사를 모두 돌립니다. `cargo xtask install`은 release 바이너리를 빌드해 설치합니다.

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
