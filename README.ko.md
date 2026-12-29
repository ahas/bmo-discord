[English](README.md) | **한국어** | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

# discord

Discord 채팅 프로바이더 `bmo-discord`입니다. 기반 라이브러리 `bmo-chat`의 채팅 프로토콜을 통해 채팅 receiver에게
Discord 역할을 합니다. 읽기 모드와 할 수 있는 일, 대화방에서 쓰는 방언(dialect)을 선언하고, 봇 계정으로 대화방을 읽으며,
선언한 동사를 보내고, 오간 말을 receiver에 넘깁니다. 사람마다 자기 계정이 자기 노드에서
`human-reader`와 `human-avatar` 목소리로 말하며, 누구든 같은 방식입니다. Discord 약관이 사용자 계정의 자동화를
금지하므로 에이전트용으로 만든 계정은 운용하지 않습니다.

## 테스트와 테스트 계정

- **테스트가 확인하는 내용**은 `docs/discord.md`의 「Tests」와 `docs/people.md`의 「Tests」에 있습니다.
- **testbed의 `personal-data` 검사는 추적되는 모든 파일을 읽어** 메일 주소, 홈 경로, 전화번호, 토큰, 사설 네트워크
  주소를 찾고, 발견한 것마다 파일, 줄, 종류를 밝힙니다(`PERSONAL-DATA.md`).
- **Discord 테스트 계정은 연결되어 있지 않으므로** 여기 있는 어떤 것도 실제 Discord 서버에서 시험된 적이 없습니다.

## 구성

| 폴더 | 내용 |
|---|---|
| `src/` | 서비스 자체 패키지: 선언, `discord-markdown` 방언, 프로토콜의 라우트, receiver 연결, 생성된 gateway 클라이언트(`seam.rs`) |
| `gateway/` | gateway. 봇 계정의 소켓, REST 호출, 프로바이더의 번호 저장소, 생성된 서비스 클라이언트(`seam.ts`)를 담은 bun 패키지이며, 테스트는 `gateway/tests/`에 있습니다 |
| `policy/` | 프로바이더의 고정값: 기능, `own-account` 모드를 지원하지 않는다고 선언할 때 쓰는 약관 문구, 번호가 속하는 범위, 방언의 한도와 작성 문장 |
| `lang/` | 이 프로바이더가 그리는, 사람이 읽는 문구: 플랫폼의 레이블과 메시지를 넘길 때 붙는 표시 |
| `tools/` | `docs/openapi.json`에서 두 클라이언트를 생성하는 `generate.ts` |
| `ops/` | 사람이 쓰는 노드로 옮기는 프로그램을 리눅스와 윈도우용으로 만들어 릴리스에 배치하는 `person-build.sh` |
| `deploy/` | 배포가 연결하는 두 서비스 유닛: Rust 서비스와 bun gateway |
| `tests/` | 서비스의 단일 테스트 하니스 `tests/main.rs`와 그 모듈: 대역 gateway(`stand_in.rs`)와 `agency/machines` 대역을 상대로 하는 선언, 대화방 모드, 듣기, health, 문서 전송, 멤버, 사람 도로 테스트, 프로그램을 대역 Discord에서 직접 돌리는 테스트와 계정의 속도 테스트 |
| `docs/` | 프로바이더가 하는 일에 대한 정식 기술 |

루트에는 서비스의 단일 패키지에 대한 Cargo 매니페스트, `testbed.toml`(이 저장소를 어떻게
테스트·검사·빌드·배포하는지에 대한 testbed 선언), testbed 검사가 읽는 한국어 대장, `settings.example.env`(두
프로세스가 읽는 모든 설정과 중립적인 예시 값), `PERSONAL-DATA.md`(여기에 절대 두어서는 안 되는 개인 정보),
`install.toml`(새 머신에 설치할 때 필요한 것으로, `bmo install`이 읽습니다), `rustfmt.toml`, `CLAUDE.md`가 있습니다.

## 문서

| 문서 | 내용 |
|---|---|
| `docs/api.md` | 프로바이더의 고정 API: 와이어 형식, 리소스, 라우트, 코드 |
| `docs/openapi.json` | 같은 API를 OpenAPI 3.1로 기술한 것으로, 두 클라이언트가 여기에서 생성됩니다 |
| `docs/boundary-api.md` | 경계: 제공하는 라우트, receiver 쪽에 하는 호출, 서비스와 gateway 사이의 이음매, 설정, 클라이언트 |
| `docs/discord.md` | 프로바이더: 선언, 소켓, 어느 계정이 대화방에 답하는지, 동사, 방언, 번호 매기기, 거부 |
| `docs/people.md` | 사람 자기 디스코드 계정: 어떤 호출이 그 계정을 쓰는지, 그 노드로 옮기는 프로그램, 본인이 정하는 자격 증명, 계정의 속도, 그 대화방과 사람의 번호 매기기, 소켓으로 다시 들어오는 메시지 |
| `PERSONAL-DATA.md` | 여기에 절대 두어서는 안 되는 개인 정보와 이를 지키는 검사 |

## 버전

- **버전은 세트 전체의 것입니다.** 빌드할 때 git 태그에서 읽으며, 패키지 버전과 gateway의 `package.json` 버전은
  움직이지 않는 자리표시 값입니다.
- **버전은 소유자가 선언한 릴리스에서만 바뀝니다.** bmo-chat의 `docs/conventions.md` 「Versions」에 적힌 대로입니다.
  커밋, 배포, 수정, 계약 변경으로는 바뀌지 않으며, 배포는 커밋으로 구별합니다.

## 빌드 검사

Cargo는 testbed의 Cargo 동사를 통해 실행되며, 공유 빌드 디렉터리 하나에서 빌드합니다. 설치된 testbed에 자체 Cargo
동사가 없으면 `bmo cargo`가 같은 동사를 수행합니다.

```sh
bmo cargo check --all-targets
bmo cargo clippy --all-targets -- -D warnings
bmo cargo fmt --check
```

gateway의 타입은 `gateway/`에서 검사합니다.

```sh
bun install
./node_modules/.bin/tsc --noEmit
```

두 이음매 클라이언트는 `docs/openapi.json`에서 생성됩니다. 이 문서를 바꾼 뒤에는 다시 생성합니다.

```sh
bun tools/generate.ts
```
