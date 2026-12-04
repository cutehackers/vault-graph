# Vault Graph

[English](README.md) | 한국어

상태: 정식 출시 전 개발 단계

Vault Graph의 목표는 하나입니다. 이미 정한 결정, 규칙, 교정을 Claude Code가 놓치지 않게
해서 같은 교정을 두 번 하지 않게 합니다. 명령 이름은 `vg` 입니다.

기억은 vault-builder가 관리하는 Vault에 저장됩니다. Vault Graph는 세 가지 일을 합니다.

1. **담기**: 세션이 끝나면 대화를 Vault에 넘깁니다. 사용자가 말한 사실은 Claude가
   `remember` 도구로 저장합니다.
2. **다듬기**: 백그라운드 작업자가 저장된 세션에서 기억할 것을 제안합니다. 모든 제안은
   사용자가 `vg review` 명령으로 승인하거나 거절합니다.
3. **꺼내기**: 세션을 시작할 때 필요한 기억을 Claude에게 알려 줍니다. 나머지는 Claude가
   `recall`, `search`, `explore_project`, `trace` 도구로 찾습니다.

Vault 파일을 직접 고치는 일은 없습니다. 모든 변경은 Vault에 들어 있는 도구를 거칩니다.

## 자동으로 일어나는 일

설치한 뒤에는 아래 일을 직접 실행할 필요가 없습니다. 원하면 각 단계를 손으로 실행할
수도 있으며, 그 방법을 단계마다 적었습니다.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/vault-graph-flow-ko-dark.svg">
  <img src="docs/assets/vault-graph-flow-ko-light.svg" alt="Vault Graph 흐름. 읽기: 세션을 시작하면 vg hook session-start 명령이 연결된 Vault 색인을 읽고 기억 요약을 세션에 넣는다. 작업 중에는 search, recall 도구가 같은 색인을 읽는다. 쓰기: basis 값이 stated인 remember 호출은 Vault의 publish-draft 검사를 거쳐 발행되고 백그라운드에서 다시 색인된다. inferred이면 Vault 검토 대기열에서 기다리고, 사람이 vg review 명령으로 승인해야 한다. 세션 종료: vg hook capture 명령이 세션을 Vault에 넘기고, 사실 추출 작업자가 날짜가 붙은 사실을 뽑으면 Vault가 .facts.md 파일로 첨부한다. 승인된 제안과 사실 파일은 다음 색인 때 색인에 들어간다." width="900">
</picture>

1. **세션을 시작하면** Vault Graph가 이 프로젝트 기억의 짧은 요약을 Claude에게 줍니다.
   고정(pin)한 기억이 맨 앞에 옵니다. 그다음 프로젝트 요약이 오고, 가장 최근 기억 5개의
   목록이 옵니다. 같은 페이지는 한 번만 나옵니다. 이때는 색인을 하지 않고 지금 있는
   색인을 그대로 읽으므로 0.5초쯤 걸립니다. Vault Graph 밖에서 바뀐 Vault 파일은 그 뒤에
   백그라운드에서 색인하고, 그 색인이 끝나면 요약과 검색에 나옵니다.
   - 직접 실행: `echo '{}' | vg hook session-start`, 또는 MCP 도구 `recall`
2. **세션이 끝나거나 Claude가 대화를 압축하면** Vault Graph가 대화를 Vault에 넘기고,
   Vault가 저장합니다.
   - 직접 실행: `vg session export --agent claude-code --out /path/outside/vaults --session ID --recapture`
3. **세션이 저장되면** 백그라운드 작업자가 로컬 모델에게 대화에서 날짜가 붙은 짧은 사실을
   뽑게 합니다. Vault는 이 사실을 저장된 세션 옆에 첨부하고, 검색은 이 사실을 단서로
   대화의 해당 부분을 찾습니다. 기본으로 켜져 있으며 `vg facts off` 명령으로 끌 수
   있습니다.
   - 직접 실행: 대기열 확인은 `vg facts status`, 처리는 `vg facts worker`
   - 선택 기능: `vg dream on`을 켜면 백그라운드 작업자가 저장된 세션에서 기억할 만한 것을
     골라 제안합니다. 세션이 저장된 뒤에 돌고, macOS에서는 매일 현지 시각 01:00에
     등록된 프로젝트를 모두 한 번씩 돕니다. 시각은 `vg dream at 02:30`처럼 바꿉니다.
     `vg review` 명령으로 승인하기 전에는 아무것도 저장되지 않습니다.
4. **사용자가 말한 사실을 Claude가 기억으로 저장하면** Vault Graph가 그 Vault를
   백그라운드에서 다시 색인합니다. 그래서 새 페이지가 검색과 다음 세션 요약에 나옵니다.
   - 직접 실행: `vg index --vault-id ID` 또는 `vg index --all-vaults`
5. **Claude가 스스로 추론한 기억은** 바로 저장되지 않습니다. 사람이 승인할 때까지 Vault
   검토 대기열에서 기다리며, 그동안 검색과 세션 요약에 나오지 않습니다.
   - 직접 실행: 프로젝트 폴더에서 `vg review`를 실행합니다. 대기 중인 제안을 하나씩
     보여주며, 어떤 글이 바뀌는지와 근거를 확인한 뒤 승인, 거절, 건너뛰기 중에서 고릅니다.
     대기 중인 제안을 한 번에 모두 승인하려면 `vg review accept --all`을 씁니다.
     승인한 기억은 백그라운드에서 색인됩니다. 목록만 보려면 `vg review list`를 씁니다.

만들어 두었지만 아직 연결되지 않은 단계가 하나 있습니다. `vg hook prompt` 명령은 사용자가
입력한 프롬프트에 Vault가 아는 개념 이름이 들어 있으면 그 개념의 기억을 출력합니다. 이
명령은 Claude Code의 UserPromptSubmit 훅으로 등록해야 동작합니다. vault-builder가 아직
이 훅을 등록하지 않습니다.

그 밖의 일은 Claude가 MCP 도구로 합니다. 찾을 때는 `recall`, `search`, `explore_project`,
`trace` 도구를, 저장할 때는 `remember`, `update_memory` 도구를 씁니다. 모든 기능과 도구,
각 기능이 읽고 쓰는 파일은 [docs/FEATURES.md](docs/FEATURES.md) 문서에 있습니다.

### 모델

사실 추출과 드리밍은 기본으로 로컬 `llama-server`의 Gemma 4 모델
(`$HOME/llm/models/gemma-4-31B-it-Q4_K_M.gguf`)을 씁니다. Claude는 사용자가 직접 고를 때만
씁니다. 고르는 명령은 `vg facts on --extractor claude`와 `vg dream on --judge claude`입니다.
로컬 서버가 답하지 않아도 Vault Graph가 Claude로 바꿔 실행하지 않습니다. 문서를 Claude
API로 보내는 명령은 없습니다. 검색, 색인, 회상은 언어 모델을 부르지 않습니다.

## 설치

Claude Code를 끈 뒤 터미널에서 아래 명령을 실행하세요. `vg` 명령과 vault-builder를
설치하고, Vault와 훅을 설정하고, MCP 서버를 등록합니다.

```bash
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/scripts/install.sh | bash
```

Claude Code를 다시 켜고 `/mcp` 화면에서 서버를 확인하세요. 그다음 Vault를 한 번
색인합니다. 처음에는 시간이 걸릴 수 있습니다.

```bash
vg index --all-vaults
```

다른 태그나 브랜치를 설치하려면 `VAULT_GRAPH_REF` 환경 변수를 정하세요. 지우려면
`--uninstall` 옵션을 붙입니다(`| bash -s -- --uninstall`). `vg` 명령만 설치하려면:

```bash
uv tool install --python 3.12 git+https://github.com/cutehackers/vault-graph.git@vX.Y.Z
```

모든 옵션, Codex 설정, MCP 등록 방법은 [docs/INSTALL.md](docs/INSTALL.md) 문서를
보세요(영어).

### 온톨로지 뷰어 (`onto`)

`onto`는 이 저장소에 함께 있는 별도 도구다. 스펙 같은 문서를 로컬 `llama-server` 모델로 읽어 엔티티와 관계를 뽑고, 브라우저 뷰어로 열어 고칠 수 있게 한다. `vg concepts extract` 명령도 이 도구를 실행해 Vault의 개념 그래프를 채운다. 이 저장소를 내려받은 폴더에서 설치한다.

```bash
uv tool install --python 3.12 -e "packages/ontology-extraction[rdf,kiwi]"
```

설치한 뒤에는 어느 프로젝트 폴더에서든 쓴다.

```bash
onto open docs/spec.md
```

설정과 모든 명령은 [packages/ontology-extraction/README.md](packages/ontology-extraction/README.md)에 있다.

## 빠른 시작

설치 명령이 setup 단계까지 이미 실행합니다. `vg` 명령만 따로 설치했을 때만 직접
실행하세요.

```bash
vg setup --agent claude --mcp --dry-run
vg setup --agent claude --mcp
```

Codex에서는 `vg setup --vault /path/to/vault --agent codex --mcp` 명령을 씁니다. 처음
색인할 때 로컬 임베딩 모델을 내려받을 수 있습니다. 그다음 써 보세요.

```bash
vg search --graph-home ~/.vault-graph "GraphRAG"
vg status --graph-home ~/.vault-graph
```

예전 안내에 나오는 `vg ask`와 `vg context` 명령은 지워졌습니다. `vg search` 명령을 쓰거나,
Claude가 `search`, `recall` 도구를 부르게 하세요.

## 자주 쓰는 명령

| 하려는 일 | 명령 |
| --- | --- |
| 모든 Vault 색인 | `vg index --all-vaults` |
| 상태와 내가 처리할 일 확인 | `vg status` |
| 검색 | `vg search "query"` |
| 결정이 나온 과정 따라가기 | `vg trace "topic"` |
| 사실 추출 상태 | `vg facts status` |
| 드리밍 상태 | `vg dream status` |
| 매일 드리밍 시각 바꾸기 | `vg dream at 01:00` |
| 기억 제안 검토 | `vg review` |
| 대기 중인 제안 모두 승인 | `vg review accept --all` |
| 개념 찾기 | `vg concepts query TERM --vault NAME` |
| 임베딩 모델 보기 | `vg embedding list --graph-home ~/.vault-graph` |
| 모델이나 모델 폴더 바꾸기 | `vg embedding use arctic-m --models-dir /path/to/models --graph-home ~/.vault-graph` |

## 임베딩 모델

검색은 로컬 임베딩 모델을 씁니다. 기본 모델은 `arctic-m` 모델이며 크기는 약 311 MB입니다.
`e5-small` 모델은 더 작고 빠르지만, 한국어와 영어 페이지가 섞인 Vault에서는 순위가
덜 정확합니다. 모델 파일은 `~/llm/models` 폴더에 있습니다. `vg embedding list` 명령으로
목록을 보고 `vg embedding use` 명령으로 바꿉니다. 바꾼 뒤 다시 색인이 끝날 때까지는
키워드 검색 결과만 나옵니다. 모델 목록은 코드의 `EMBEDDING_PRESETS` 값에 있습니다.
시간, 메모리, 업그레이드 절차는 [docs/INSTALL.md](docs/INSTALL.md#embedding-model)
문서를 보세요(영어).

## 소스에서 개발하기

```bash
git clone https://github.com/cutehackers/vault-graph.git
cd vault-graph
uv sync
uv tool install --python 3.12 -e .
```

재사용 패키지, 빌드, 그래프 백엔드는 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)
문서를 보세요(영어).

## 더 읽을 문서

아래 문서는 영어로만 있습니다.

- [docs/INSTALL.md](docs/INSTALL.md): 설치 옵션, setup, MCP 등록, 임베딩 모델
- [docs/FEATURES.md](docs/FEATURES.md): 모든 기능, 명령, MCP 도구, 리소스, 프롬프트
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): 소스 작업과 재사용 패키지
- [CHANGELOG.md](CHANGELOG.md): 릴리스별 변경 내용
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): 소스 구조와 조립 방식
- [docs/DECISIONS.md](docs/DECISIONS.md): 확정된 설계 결정
- [docs/PUBLISHING.md](docs/PUBLISHING.md): 릴리스 절차

## 라이선스

MIT 라이선스입니다. [`LICENSE`](LICENSE) 파일을 보세요.
