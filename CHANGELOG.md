# 변경 기록

커밋에서 만든다 — `git cliff`. 손으로 고치지 않는다.

## 0.3.1 — 2026-12-31

### 유지

- **deps** — 사이트의 ws를 8.23.4로 올려 새 취약점을 없앤다 ([#184](https://github.com/minjun0219/mdwire/pull/184))
- **deps** — 사이트의 ws 취약점을 없앤다 ([#183](https://github.com/minjun0219/mdwire/pull/183))
- **deps** — 배포 7일이 지난 버전만 Dependabot이 제안하게 한다 ([#181](https://github.com/minjun0219/mdwire/pull/181))
- **deps** — bump the patch group across 1 directory with 15 updates ([#179](https://github.com/minjun0219/mdwire/pull/179))
- **deps** — bump the patch group across 1 directory with 5 updates ([#178](https://github.com/minjun0219/mdwire/pull/178))
- **deps** — 사이트의 domutils와 css-what 취약점을 없앤다 ([#180](https://github.com/minjun0219/mdwire/pull/180))

## 0.3.0 — 2026-12-28

### 깨지는 변경

- **core** — 메일 본문용 email-html 채널을 더한다 ([#159](https://github.com/minjun0219/mdwire/pull/159))

### 새로 할 수 있는 것

- **harness** — 화면 부품을 빼고 채점하는 --ignore-wrappers를 더한다 ([#173](https://github.com/minjun0219/mdwire/pull/173))
- **core** — 슬랙 미리보기가 구분 줄이 올 때까지 표 헤더 줄을 보류한다 ([#171](https://github.com/minjun0219/mdwire/pull/171))
- **npm** — limit 에 Infinity 를 주면 나누지 않는다 ([#158](https://github.com/minjun0219/mdwire/pull/158))

### 고친 것

- **core** — 링크 제목을 주소에서 뺀다 ([#176](https://github.com/minjun0219/mdwire/pull/176))
- **core** — 꺾쇠로 감싼 링크 주소에서 꺾쇠를 뺀다 ([#175](https://github.com/minjun0219/mdwire/pull/175))
- **core** — 링크 주소의 괄호 짝을 센다 ([#168](https://github.com/minjun0219/mdwire/pull/168))
- **core** — 본문의 HTML 엔티티를 글자로 풀어 낸다 ([#167](https://github.com/minjun0219/mdwire/pull/167))
- 사용자에게 보이는 메시지를 영어로 쓴다 ([#152](https://github.com/minjun0219/mdwire/pull/152))
- **core** — 조각마다 다시 여는 마크업이 출력을 불리지 않는다 ([#149](https://github.com/minjun0219/mdwire/pull/149))
- **core** — 인라인 태그마다 줄 끝까지 다시 훑지 않는다 ([#145](https://github.com/minjun0219/mdwire/pull/145))

### 성능

- **core** — 큰 블록을 나눌 때 열린 스팬을 다시 훑지 않는다 ([#150](https://github.com/minjun0219/mdwire/pull/150))

### 문서

- **harness** — mdwire-check를 저장소 밖에 설치하는 방법을 적는다 ([#174](https://github.com/minjun0219/mdwire/pull/174))
- **telegram** — 자동 링크를 막지 않기로 정하고 이유를 적는다 ([#165](https://github.com/minjun0219/mdwire/pull/165))
- **telegram** — 텔레그램 한도와 자동 링크 실측 결과를 적는다 ([#164](https://github.com/minjun0219/mdwire/pull/164))
- **slack** — chat.update 실측 결과를 적는다 ([#163](https://github.com/minjun0219/mdwire/pull/163))
- **slack** — 슬랙 세 경로를 markdown_text 하나로 안내한다 ([#162](https://github.com/minjun0219/mdwire/pull/162))
- 새로 쓰는 설명 주석은 영어와 한국어를 같이 쓴다 ([#153](https://github.com/minjun0219/mdwire/pull/153))
- 보안 정책(SECURITY.md)을 둔다 ([#148](https://github.com/minjun0219/mdwire/pull/148))

### 유지

- **deps** — bump the patch group across 1 directory with 22 updates ([#161](https://github.com/minjun0219/mdwire/pull/161))
- **deps** — bump the patch group across 1 directory with 4 updates ([#160](https://github.com/minjun0219/mdwire/pull/160))
- **deps** — bump rust-lang/crates-io-auth-action ([#155](https://github.com/minjun0219/mdwire/pull/155))
- **deps** — Dependabot 이 패치 업데이트를 매주 묶어 올리게 한다 ([#154](https://github.com/minjun0219/mdwire/pull/154))
- **release** — 게시 잡의 npm 판을 정확히 고정한다 ([#147](https://github.com/minjun0219/mdwire/pull/147))
- **deps** — serde_json 을 1.0.157 로 올린다 ([#146](https://github.com/minjun0219/mdwire/pull/146))

## 0.2.2 — 2026-12-02

### 고친 것

- **core** — 이스케이프된 `\<` 는 태그 후보로 붙들지 않는다 ([#141](https://github.com/minjun0219/mdwire/pull/141))
- **core** — 긴 HTML 태그를 스트리밍에서 끝까지 붙든다 ([#140](https://github.com/minjun0219/mdwire/pull/140))

## 0.2.1 — 2026-11-25

### 유지

- **deps** — 의존성을 같은 major 안에서 최신으로 올린다 ([#136](https://github.com/minjun0219/mdwire/pull/136))

## 0.2.0 — 2026-11-18

### 깨지는 변경

- **core** — 슬랙 레거시 mrkdwn 출력 채널을 더한다 ([#131](https://github.com/minjun0219/mdwire/pull/131))

### 새로 할 수 있는 것

- **core** — 옵시디언 노트 채널을 더하고 GitHub 은 이스케이프한 달러를 지킨다 ([#121](https://github.com/minjun0219/mdwire/pull/121))

### 고친 것

- **core** — 단어 안 밑줄은 밑줄로 연 강조만 닫는다 ([#122](https://github.com/minjun0219/mdwire/pull/122))

### 성능

- **core** — 옵시디언 위키링크를 찾을 때 같은 줄을 다시 훑지 않는다 ([#125](https://github.com/minjun0219/mdwire/pull/125))

### 테스트

- **npm** — 스모크가 wrangler 의 자식 프로세스까지 내린다 ([#123](https://github.com/minjun0219/mdwire/pull/123))

### 유지

- **deps** — 의존성을 같은 major 안에서 최신으로 올린다 ([#134](https://github.com/minjun0219/mdwire/pull/134))
- **deps** — 의존성을 같은 major 안에서 최신으로 올린다 ([#133](https://github.com/minjun0219/mdwire/pull/133))
- **release** — 깨지는 변경이면 minor 를 올리고 홑별표는 기울임으로 둔다 ([#130](https://github.com/minjun0219/mdwire/pull/130))
- **deps** — 의존성을 같은 major 안에서 최신으로 올린다 ([#126](https://github.com/minjun0219/mdwire/pull/126))

## 0.1.14 — 2026-10-10

### 고친 것

- **npm** — Cloudflare Workers 에서 첫 호출에 죽던 것을 고친다 ([#118](https://github.com/minjun0219/mdwire/pull/118))

## 0.1.13 — 2026-10-06

### 고친 것

- 링크 파서의 경계 입력과 이미지 대체 텍스트 처리 ([#111](https://github.com/minjun0219/mdwire/pull/111))

### 유지

- 만든 사람을 패키지와 사이트 메타데이터에 적는다 ([#113](https://github.com/minjun0219/mdwire/pull/113))

## 0.1.12 — 2026-10-04

### 새로 할 수 있는 것

- **npm** — lezer 확장 — @lezer/markdown 이 mdwire 규칙으로 강조를 읽는다 ([#103](https://github.com/minjun0219/mdwire/pull/103))
- **core** — 추측으로 짝지은 강조를 세고 슬랙은 글자 별표를 이스케이프한다 ([#102](https://github.com/minjun0219/mdwire/pull/102))

### 고친 것

- **core** — 여는 쪽이 막힌 강조를 같은 줄의 거울 마커와 짝짓는다 ([#100](https://github.com/minjun0219/mdwire/pull/100))
- **core** — 슬랙에서 겹친 강조가 조사 앞에서 깨지지 않게 한다 ([#99](https://github.com/minjun0219/mdwire/pull/99))

### 문서

- 사이트 주소를 minjun.kim/mdwire 로 고친다 ([#108](https://github.com/minjun0219/mdwire/pull/108))
- 한국어 문서를 korean-writing 점검대로 다듬는다 ([#98](https://github.com/minjun0219/mdwire/pull/98))

## 0.1.11 — 2026-10-02

### 새로 할 수 있는 것

- 코딩 에이전트가 mdwire 를 찾고 고르게 한다 ([#92](https://github.com/minjun0219/mdwire/pull/92))

### 고친 것

- context7.json 을 스키마 한도 안으로 줄이고 CI 에서 검증한다 ([#94](https://github.com/minjun0219/mdwire/pull/94))

### 문서

- 공개 API 문서 주석을 영어로 쓴다 ([#95](https://github.com/minjun0219/mdwire/pull/95))

### 유지

- **binaries** — 플랫폼마다 그 바이너리로 전체 시험을 돌린다 ([#88](https://github.com/minjun0219/mdwire/pull/88))

## 0.1.10 — 2026-10-01

### 깨지는 변경

- 입력 표기 옵션을 걷어낸다 ([#84](https://github.com/minjun0219/mdwire/pull/84))

### 고친 것

- **core** — 슬랙에서 조사 앞 구두점 강조에 워드 조이너를 끼운다 ([#85](https://github.com/minjun0219/mdwire/pull/85))

### 문서

- 사이트와 README 의 어색한 영어 표현을 다듬는다 ([#86](https://github.com/minjun0219/mdwire/pull/86))

### 유지

- **release** — Linux arm64 · Windows 바이너리를 더하고 PR 에서 돌려 본다 ([#87](https://github.com/minjun0219/mdwire/pull/87))
- 한국어 용어를 맞추고 CLI · 바인딩 오류 메시지를 다듬는다 ([#77](https://github.com/minjun0219/mdwire/pull/77))
- **release** — 그새 main 이 움직였으면 release PR 을 건드리지 않는다 ([#79](https://github.com/minjun0219/mdwire/pull/79))

## 0.1.9 — 2026-10-01

### 새로 할 수 있는 것

- **core** — 보고가 채널에 맞춰 바꾼 것도 센다 ([#66](https://github.com/minjun0219/mdwire/pull/66))
- **core** — 노션에는 표를 table 태그로 낸다 ([#63](https://github.com/minjun0219/mdwire/pull/63))
- **core** — 노션에서 강조를 줄마다 닫는다 ([#62](https://github.com/minjun0219/mdwire/pull/62))
- **core** — 노션 페이지 채널을 더한다 ([#61](https://github.com/minjun0219/mdwire/pull/61))

### 고친 것

- **core** — GitHub 에서 줄 첫머리 인라인 태그를 살린다 ([#65](https://github.com/minjun0219/mdwire/pull/65))
- **cli** — --이름=값 형식도 받는다 ([#64](https://github.com/minjun0219/mdwire/pull/64))

### 문서

- 한국어 문구를 다듬고 용어를 맞춘다 ([#76](https://github.com/minjun0219/mdwire/pull/76))
- **spec** — 불릿과 표를 다시 쓰는 이유를 적는다 ([#67](https://github.com/minjun0219/mdwire/pull/67))

### 유지

- **release** — 배포물이 바뀐 커밋으로만 판을 낸다 ([#73](https://github.com/minjun0219/mdwire/pull/73))

## 0.1.8 — 2026-09-30

### 새로 할 수 있는 것

- **core** — 스트리밍 미리보기를 기본으로 둔다 ([#58](https://github.com/minjun0219/mdwire/pull/58))
- **core** — 브라우저 채널 정책을 옵션으로 연다 ([#56](https://github.com/minjun0219/mdwire/pull/56))
- **npm** — React 컴포넌트와 구조 출력을 더한다 ([#55](https://github.com/minjun0219/mdwire/pull/55))
- **core** — 조각 한도를 호출자가 정한다 ([#54](https://github.com/minjun0219/mdwire/pull/54))
- **core** — 브라우저에 넣을 html 채널을 더한다 ([#53](https://github.com/minjun0219/mdwire/pull/53))
- **core** — GitHub 코멘트 채널을 더한다 ([#52](https://github.com/minjun0219/mdwire/pull/52))

### 고친 것

- **core** — 미리보기에서 코드 스팬을 인라인 층이 닫는다 ([#59](https://github.com/minjun0219/mdwire/pull/59))

### 문서

- **examples** — React 스트리밍 비교 예제를 둔다 ([#57](https://github.com/minjun0219/mdwire/pull/57))
- **agents** — 게이트를 CI 와 맞추고 저장소 지도를 둔다 ([#50](https://github.com/minjun0219/mdwire/pull/50))

## 0.1.7 — 2026-09-29

### 유지

- **readme** — 영어·한국어 README 가 같이 가는지 본다 ([#48](https://github.com/minjun0219/mdwire/pull/48))

## 0.1.6 — 2026-09-29

### 고친 것

- **release** — npm 11 을 전역 설치 대신 npx 로 쓴다 ([#46](https://github.com/minjun0219/mdwire/pull/46))

### 성능

- **core** — 붙든 `[`·`<!--` 를 조각마다 처음부터 다시 훑지 않는다 ([#45](https://github.com/minjun0219/mdwire/pull/45))

## 0.1.5 — 2026-09-29

### 문서

- **readme** — 레지스트리 설치 줄을 더한다 ([#43](https://github.com/minjun0219/mdwire/pull/43))

## 0.1.4 — 2026-09-29

### 새로 할 수 있는 것

- **npm** — 패키지 이름을 @minjun0219/mdwire 로 바꾼다 ([#41](https://github.com/minjun0219/mdwire/pull/41))

## 0.1.3 — 2026-09-29

### 유지

- **release** — crates.io 와 npm 에 Trusted Publishing 으로 올린다 ([#39](https://github.com/minjun0219/mdwire/pull/39))

## 0.1.2 — 2026-09-29

### 새로 할 수 있는 것

- **cli** — --report 를 여러 문서에 한 번에 돌린다 ([#37](https://github.com/minjun0219/mdwire/pull/37))

### 문서

- **readme** — 한국어 README 를 두고 v0.1.1 에 맞춘다 ([#30](https://github.com/minjun0219/mdwire/pull/30))
- **spec** — 채널 한도가 무엇을 세는지 적는다 ([#35](https://github.com/minjun0219/mdwire/pull/35))

### 테스트

- **corpus** — 줄을 넘는 mrkdwn 홑별표를 코퍼스로 고정한다 ([#36](https://github.com/minjun0219/mdwire/pull/36))

### 유지

- **npm** — 스모크에서 Bun 확인이 실제로 돌게 한다 ([#31](https://github.com/minjun0219/mdwire/pull/31))

## 0.1.1 — 2026-09-29

### 새로 할 수 있는 것

- append-only 계약 · 입력 방언 · 정규화 리포트 ([#27](https://github.com/minjun0219/mdwire/pull/27))
- **go** — Go 이식 — 코퍼스와 러스트 대조를 통과한다 ([#25](https://github.com/minjun0219/mdwire/pull/25))
- **wasm** — npm 패키지가 맨 Node 에서도 돌고 릴리스에 산출물이 붙는다 ([#20](https://github.com/minjun0219/mdwire/pull/20))

### 고친 것

- **core** — 추측으로 연 마커를 닫지 않는다 ([#23](https://github.com/minjun0219/mdwire/pull/23))
- **core** — 슬랙·텔레그램 실측에 맞춰 범위를 다시 잡는다 ([#22](https://github.com/minjun0219/mdwire/pull/22))

### 문서

- **design** — 다른 변환기를 같은 척도로 나란히 잰다 ([#26](https://github.com/minjun0219/mdwire/pull/26))

### 테스트

- **harness** — 무작위 입력 퍼즈로 불변식을 지킨다 ([#24](https://github.com/minjun0219/mdwire/pull/24))

### 유지

- **release** — 버전 올리기를 release PR 로 자동화한다 ([#28](https://github.com/minjun0219/mdwire/pull/28))

## 0.1.0 — 2026-09-22

### 새로 할 수 있는 것

- **wasm** — npm 패키지를 만들고 CI 가 실제로 불러 본다 ([#18](https://github.com/minjun0219/mdwire/pull/18))
- **harness** — 내용이 사라졌는지 재는 규칙 ([#7](https://github.com/minjun0219/mdwire/pull/7))
- **core** — 스트리밍 중간 스냅샷을 보낼 수 있게 close_open
- **wasm** — 브라우저·npm 바인딩
- **cli** — 인자 파싱과 스트리밍 모드
- **core** — 파서·채널 렌더러·안전 분할·스트리밍
- mdwire 뼈대 — 스트리밍 마크다운 채널 렌더러

### 고친 것

- **core** — 백틱을 담은 코드 스팬을 제대로 감싼다 ([#15](https://github.com/minjun0219/mdwire/pull/15))
- **core** — 역슬래시 탈출을 읽는다 ([#14](https://github.com/minjun0219/mdwire/pull/14))
- **core** — 표에서 넘치는 칸을 버리지 않는다 ([#13](https://github.com/minjun0219/mdwire/pull/13))
- **review** — 조각 경계에서 갈라진 범위를 좁아졌다고 세지 않는다 ([#12](https://github.com/minjun0219/mdwire/pull/12))
- **core** — 짝 없는 백틱 런은 글자로 되돌린다 ([#11](https://github.com/minjun0219/mdwire/pull/11))
- **core** — 마커 뒤의 탭도 공백으로 친다 ([#10](https://github.com/minjun0219/mdwire/pull/10))
- **core** — 한도보다 긴 주소는 링크로 내지 않는다 ([#9](https://github.com/minjun0219/mdwire/pull/9))
- **core** — 태그 한가운데서 조각을 끊지 않는다 ([#8](https://github.com/minjun0219/mdwire/pull/8))
- **core** — CJK 판정을 표시 폭과 분리한다 ([#6](https://github.com/minjun0219/mdwire/pull/6))
- **core** — 코드 스팬이 백틱 런 안쪽에서 잘못 닫히던 것 ([#5](https://github.com/minjun0219/mdwire/pull/5))
- **harness** — void 요소를 안 닫혔다고 세던 것 ([#3](https://github.com/minjun0219/mdwire/pull/3))
- 실제 문서 2281개를 훑어 나온 고장들 ([#2](https://github.com/minjun0219/mdwire/pull/2))
- **core** — 슬랙 취소선을 `~~` 로 낸다
- **harness** — 채점기가 정상 출력을 고장으로 신고하던 다섯
- **core** — 실제 문서 229개를 돌려 잡은 셋
- **core** — 구두점 뒤에 오는 닫는 마커가 안 닫히던 것
- **core** — CRLF 잔재와 세 개짜리 마커 런

### 성능

- **bench** — 디렉토리를 받아 실제 문서로 재는 모드
- **bench** — 스트리밍 서명 후보를 재는 계측 리그

### 문서

- **spec** — frontmatter 를 떼지 않는 이유를 적는다 ([#17](https://github.com/minjun0219/mdwire/pull/17))
- **spec** — 인용 안에서 블록이 다시 열리지 않는 것을 적는다 ([#16](https://github.com/minjun0219/mdwire/pull/16))
- **design** — CJK 정책 "제각각"에 수치를 붙인다 ([#4](https://github.com/minjun0219/mdwire/pull/4))
- **spec** — 처리량을 절대값 대신 상대비로 적는다
- v0.1 확정안 — 채널 셋, 정규화는 복구+정돈까지, 표는 고정폭

### 테스트

- **harness** — 코퍼스 실행기와 구현 중립 채점기

### 유지

- PR 에서 게이트를 자동으로 돌린다 ([#1](https://github.com/minjun0219/mdwire/pull/1))

