# AGENTS.md

## 이 저장소가 푸는 문제

에이전트가 만든 마크다운을 채팅 채널로 내보낼 때 깨지지 않게 한다. 자세한 근거와
실측은 `DESIGN.md`.

## 규칙

- **코어에 의존성을 추가하지 않는다.** `crates/mdwire-core`는 std만 쓴다. 의존이
  필요하면 바인딩·CLI 층에 둔다. 기성 파서를 끌어오자는 제안은 `DESIGN.md`의
  "파싱 범위는 출력이 정한다"를 먼저 읽는다.
- **코퍼스가 정본이다.** 동작을 바꾸면 `corpus/`에 케이스를 더한다. 실제로 겪은
  고장만 넣는다.
- **성능이 기능보다 앞선다.** 스트리밍 경로는 조각마다 불린다. 할당과 복사를 센다.
- 커밋·PR 제목은 Conventional Commits + 한국어 요약. Dependabot 이 여는 PR 은 예외로, 봇이 정한 제목
  (`chore(deps): bump …`)을 그대로 둔다 — 설정으로는 접두사와 그룹 이름만 바꿀 수 있다.
- **사용자에게 보이는 글은 영어로 쓴다.** CLI 도움말·오류, npm 이 던지는 오류, `--batch` 의 `error`
  필드, `expect`·`panic` 메시지가 그렇다. `--batch` 의 `error` 글은 Rust·Go 가 같아야 한다(대조 시험이
  본다). 시험의 단언 메시지는 밖에 안 보이니 한국어로 둬도 된다.
- **주석은 둘로 나눈다.** 저장소 밖에서 읽히는 **공개 API 문서는 영어만** — 러스트 공개 항목의 `///`·`//!`
  (docs.rs), Go 공개 이름의 doc 주석(pkg.go.dev), npm 의 `.d.ts`·JSDoc 과 `#[wasm_bindgen]` 항목의 `///`
  (에디터 호버). 그 밖의 **설명 주석**(함수 안의 근거, 비공개 항목, 시험)은 **영어와 한국어를 같이 쓴다** —
  영어를 먼저, 같은 뜻의 한국어를 바로 아래에. 새로 쓰거나 고치는 주석부터 그렇게 하고, 손대지 않은 기존
  한국어 주석은 그대로 둔다. 고칠 때는 두 벌을 같이 고친다 — 한쪽만 고치면 어긋난다. **병기 주석을 쓰거나
  고쳤으면 커밋 전에 두 벌이 같은 뜻인지 대조한다.** 대조 기준은 `.claude/agents/bilingual-comments.md` 다
  — Claude Code 는 그 서브에이전트를 부르고, 다른 도구는 그 기준대로 스스로 대조한다. 설계 근거의 정본은
  `SPEC.md`·`DESIGN.md` 다.
- 공개 저장소다. 개인 경로·내부 도구 이름·다른 저장소 이야기를 남기지 않는다.
- **README 는 영어(`README.md`)·한국어(`README.ko.md`) 두 벌이 같이 간다.** 한쪽을 고치면
  같은 커밋에서 다른 쪽도 고친다. 절 구성·코드 블록·링크가 어긋나면 CI 가 멈춘다
  (`scripts/readme-sync.sh`).

## 브랜치

`main` 에는 PR 로만 들어간다(브랜치 룰셋). 머지는 squash 로 — `main` 에 머지 커밋을
만들지 않는다.

게이트는 CI(`ci.yml`)와 같다. 통과 전에 커밋하지 않는다.

```sh
./scripts/readme-sync.sh
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings
cargo build -p mdwire-wasm --target wasm32-unknown-unknown
cargo build -p mdwire-cli && (cd go && test -z "$(gofmt -l .)" && go vet ./... \
  && MDWIRE_RUST=../target/debug/mdwire go test ./...)   # 없으면 러스트 대조가 조용히 빠진다
./scripts/build-npm.sh && CI=1 ./scripts/smoke.sh          # Node · Bun · Workers · TypeScript
(cd examples/react-streaming && npm install && npm run build)  # 예제는 pkg/ 를 쓴다
(cd site && pnpm install --frozen-lockfile && pnpm run check && pnpm run build)  # site/ 를 바꿨을 때
```

Go 이식의 기대값은 Rust CLI에서 뽑는다(`go/testdata/regen.sh`) — 코어 동작을 바꾸면 다시 뽑는다.

## 지도

- `crates/mdwire-core` — 코어(std만, lib 이름 `mdwire`). crates.io 게시
- `crates/mdwire-cli` — `mdwire` CLI. crates.io 게시
- `crates/mdwire-wasm` — npm `@minjun0219/mdwire`의 바인딩(`scripts/build-npm.sh`)
- `crates/mdwire-harness` — 코퍼스 대조·불변식 채점(`mdwire-check`), `crates/mdwire-bench` — 할당·처리량
- `go/` — Go 이식, `corpus/` — 정본 케이스
- `skills/mdwire/SKILL.md` — 코딩 에이전트용 스킬(Agent Skills 형식). `.claude-plugin/` 이 저장소를 Claude Code
  플러그인 마켓플레이스로 만든다. `context7.json` 은 Context7 색인 설정. 공개 API·채널이 바뀌면 스킬과 `rules` 도 고친다
- `site/` — 문서·데모 사이트(Astro, 독립 패키지). npm 에 올라간 패키지를 쓴다. 쓸 판(`site/mdwire-version`)은
  릴리스 PR 이 고치니 손대지 않는다. 배포는 `site/README.md`

## 릴리스

버전·`CHANGELOG.md`·README 설치 줄의 버전(릴리스 URL · 상태 줄)은 손으로 고치지 않는다. main 에 **배포물을 바꾼**
커밋(코어·CLI·wasm·Go 이식의 소스, 매니페스트·잠금, npm 패키징 — 시험 제외)이 들어오면
`release-pr.yml` 이 `release: X.Y.Z` PR 을 열어 두고(사이트·예제·문서·시험·CI 만 바꾼 커밋으로는 안 연다), 그걸 squash 로 머지하는 것이
릴리스다 — 머지된 커밋에서 바이너리 검증(`binaries.yml`, 네 플랫폼 빌드·실행·묶기)이 통과하면
`vX.Y.Z` · `go/vX.Y.Z` 태그와 GitHub Release 가 따라 나온다. 버전은 패치가 자동으로 오르고,
깨지는 변경이 있으면 0.x 라도 minor 가 오른다(`0.1.15` → `0.2.0`). 다른 버전은 main 의
`[workspace.package] version` 으로 정한다.

**공개 API 를 빼거나 바꾸는 변경은 깨지는 변경이다** — 폐기 예고 없이 바로 빼더라도 그렇다. 공개 API 는
러스트 `mdwire-core` 의 공개 항목, CLI 의 플래그와 출력 형식, npm 의 내보낸 이름과 `.d.ts`, Go 의 공개
이름, 채널 이름이다. 그런 PR 은 제목에 `!` 를 붙이고(`refactor!: …`), 본문에 하류가 고칠 것을 적는다.
squash 커밋 제목이 곧 PR 제목이라 `!` 가 그대로 남고, 이것으로 `prepare-release.sh` 가 minor 를 올리고
`cliff.toml` 이 변경 기록 맨 위 「깨지는 변경」에 따로 묶는다. "아직 사용자가 없다"는 판단 근거가 되지
않는다 — 공개 패키지의 사용자는 이슈를 열기 전까지 보이지 않는다.
crates.io(`mdwire-core` · `mdwire-cli`)와 npm(`@minjun0219/mdwire`)도 `release.yml` 이 Trusted
Publishing 으로 올린다 — 저장소에 토큰을 두지 않는다. 레지스트리에 아직 없는 이름의 첫 판만
사람이 토큰으로 올린다.
