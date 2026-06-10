# neo-prism: 결정론적 ECS 게임엔진 (Rust) — 기술 스택 & 단계별 플랜

## Context

빈 레포에서 시작하는 그린필드. 이 프로젝트는 **게임엔진이자 ECS 프레임워크**다 — 엔진 위에서 만드는 게임 자체가 ECS로 작성된다. 그리고 시뮬레이션은 **크로스플랫폼 결정론**(Mac↔Windows 유저가 같은 락스텝/롤백 멀티플레이 세션 가능)을 보장해야 한다. 개발은 macOS(Apple Silicon)에서만 하고 Windows/Linux를 완벽 지원한다. 바이브코딩(AI가 코드 대부분 작성)이므로 컴파일러·테스트·CI가 검증을 담당하는 구조가 제1원칙.

확정 결정:
- 언어: **Rust** (stable), 타겟: 데스크톱 Win/macOS/Linux
- 렌더링: 2D 우선, 3D 확장 가능한 추상화
- **ECS 완전 자작** (sparse-set 기반, ECS API가 곧 제품)
- **시뮬레이션 수학은 고정소수점(fixed-point)** — 크로스플랫폼 락스텝의 전제 (Photon Quantum 방식). 부동소수점은 플랫폼/CPU마다 결과가 미세하게 달라 락스텝에 쓸 수 없음
- 진행 방식: **마일스톤 하나씩 순서대로**, 각 마일스톤 완료·검증 후 다음으로

## 설계 원칙

1. **결정론은 아키텍처다, 기능이 아니다.** 시뮬레이션 영역(ECS 상태, 게임플레이, 물리)에는 f32/f64 진입 금지 — clippy `disallowed-types`로 기계적으로 강제. 렌더링/오디오는 f32 자유 (Extract 경계에서 fixed→f32 변환).
2. **시뮬레이션 = 순수 함수**: `step(state, tick_inputs) → state`. 렌더링·시간·OS와 완전 분리. 이 형태가 곧 락스텝/롤백/리플레이의 기반.
3. **unsafe가 필요한 플랫폼 계층은 산다**(winit, wgpu, cpal, cosmic-text). 엔진 정체성인 ECS·시뮬레이션 수학·물리·렌더 로직은 직접 구현. 전 크레이트 `#![forbid(unsafe_code)]`.
4. **외부 크레이트는 facade 뒤에 격리** — winit/wgpu 타입은 래퍼 크레이트 밖으로 나가지 않음.
5. **v1은 단일 스레드 결정론적 스케줄러.** AI가 짠 병렬 코드의 레이스는 테스트로 못 잡고, 락스텝엔 결정적 순서가 필수. 병렬화는 한참 뒤.

## 결정론 아키텍처 (핵심 섹션)

- **스칼라**: `Fx` = Q32.32 고정소수점 (i64 기반). 산술은 `fixed` 크레이트 사용(정수 연산만이라 본질적으로 결정론적, 오버플로/라운딩 시맨틱이 검증됨 — 직접 재구현은 학습가치 대비 버그 비용 큼). **sqrt/sin/cos/atan2는 직접 구현** (CORDIC 또는 LUT — 결정론적 초월함수는 제품의 일부).
- **수학 타입**: `FxVec2`, `FxRect`, `FxRot2`(각도), `FxTransform2D` 전부 자작. glam은 렌더 측(f32, GPU 행렬)에서만 사용.
- **RNG**: PCG32 직접 구현 (~30줄), 시드는 시뮬레이션 상태의 일부.
- **금지 규칙** (CLAUDE.md + lint로 강제):
  - 시뮬레이션 크레이트에서 f32/f64 금지 (`clippy.toml` disallowed-types)
  - 시뮬레이션에서 `HashMap`/`HashSet` 순회 금지 (Rust는 프로세스마다 해시 시드가 달라 순회 순서 비결정적) — Vec/BTreeMap 또는 정렬된 순회만
  - 시뮬레이션에서 시스템 시간/스레드/IO 접근 금지 — 입력은 오직 `TickInput`으로
- **검증 장치 (CI)**: 고정소수점 연산 배터리 + 시뮬레이션 N틱 실행 → 상태 해시를 3-OS 매트릭스에서 비교. **크로스플랫폼 결정론이 매 커밋마다 증명됨.**
- **리플레이 = 결정론의 일상 감시자**: 틱별 입력 기록 → 재생 → 해시 일치. M3부터 상시 운용.
- **멀티플레이 대비 설계 (지금 만들진 않음)**: 락스텝 = 입력만 교환(시뮬레이션이 틱+입력 순수 함수면 공짜). 롤백 = 월드 스냅샷/복원 필요 → 컴포넌트는 Clone 가능한 plain data로 유지, sparse-set 스토리지는 본질적으로 memcpy 친화적. 스냅샷 API는 M10+.

## ECS 설계 (제품의 심장)

**sparse-set 기반 완전 자작.** archetype보다 단순하고(이동 없음, 삽입/삭제 빠름), safe Rust로 구현 가능하며, 순회 순서를 완전히 통제할 수 있어 결정론 요구와 궁합이 최상.

- `Entity = { index: u32, generation: u32 }` — 할당은 free-list 기반 결정적 순서
- 컴포넌트별 `SparseSet<T>`: sparse(페이지드 인덱스) + dense(`Vec<Entity>` + `Vec<T>`). swap-remove 삭제 — 순서가 바뀌어도 "같은 연산 시퀀스 → 같은 순서"라 락스텝에 문제없음
- `Query<(&A, &mut B)>`: 가장 작은 set을 기준으로 순회 + 멤버십 체크. 보로우 충돌은 런타임 체크(RefCell류) — v1 단일 스레드라 충분
- `Resources`: TypeMap. `Events<T>`: 더블 버퍼. `Commands`: 지연 버퍼, 스테이지 끝에 삽입 순서대로 적용(결정적)
- `Schedule`: 명시적 순서 등록의 시스템 리스트, 스테이지 = `Startup → Input → FixedUpdate(×n) → Update → Extract → Render`
- 게임 코드가 쓰는 API가 곧 제품 — demos가 API 품질의 리트머스

## 의존성 경계 (build vs buy)

| 영역 | 결정 | 선택 |
|---|---|---|
| **ECS** | **build** | sparse-set 자작 (위 설계) |
| **시뮬레이션 수학** | **build** | `Fx`(Q32.32, 산술만 `fixed` 크레이트) + 벡터/트랜스폼/초월함수 자작 |
| **물리** | **build** | Box2D-Lite 경로, 고정소수점, 4단계 점진 |
| **렌더러** | **build** | wgpu 위에 직접 |
| RNG | **build** | PCG32 직접 |
| 윈도잉 | buy | `winit` 0.30.x (`ApplicationHandler` + `Arc<Window>`) |
| GPU API | buy | `wgpu` (Metal/Vulkan/DX12, 최신 major 핀) |
| 렌더 수학 | buy | `glam` (렌더 측 전용, f32) |
| 오디오 I/O | buy | `cpal` — 믹서는 직접 (f32 OK, 비시뮬레이션) |
| 디코딩 | buy | `image`(png), `symphonia`(ogg/wav) |
| 텍스트 셰이핑 | buy | `cosmic-text` + `etagere` — 아틀라스/렌더링은 직접 |
| 기타 | buy | `serde`+`ron`, `notify`, `bytemuck`, `thiserror`, `pollster`, `tracing` |

## Workspace 구조

```
neo-prism/
├── Cargo.toml          # workspace: 중앙 의존성/lint/버전 핀
├── CLAUDE.md           # 규약의 단일 진실 공급원 (결정론 규칙 포함)
├── crates/
│   ├── np_core         # Entity/Handle/slotmap, 시간 타입
│   ├── np_math         # Fx, FxVec2, FxRect, FxTransform2D, 초월함수, PCG32 ← f32 금지 영역
│   ├── np_ecs          # 자작 ECS: SparseSet/World/Query/Resources/Events/Commands/Schedule
│   ├── np_platform     # winit 래핑 (타입 비유출)
│   ├── np_input        # raw 이벤트 → TickInput (시뮬레이션의 유일한 입력 통로)
│   ├── np_gpu          # wgpu 래핑: 디바이스/서피스/버퍼/draw 통계
│   ├── np_render       # 패스 시스템, 스프라이트 배처, Camera2D, 텍스트 (f32/glam 영역)
│   ├── np_assets       # AssetServer, Handle<T>, 핫 리로드
│   ├── np_audio        # cpal + 자작 믹서
│   ├── np_physics      # 2D 물리, 고정소수점 — np_math만 의존 ← f32 금지 영역
│   ├── np_app          # 게임 루프, 고정 타임스텝, Extract(fixed→f32), 리플레이, 배선
│   └── np              # 우산 크레이트 (prelude) — 게임은 이것만 의존
├── demos/              # 마일스톤별 실행 데모 + 최종 demo_arena
└── .github/workflows/ci.yml
```

의존 규칙: **(a)** `np_render`는 ECS를 모른다 — `FrameData`(f32 draw list) 입력. **(b)** `np_physics`/`np_math`는 f32 금지 + OS/IO 무접촉(headless 100%). **(c)** 시뮬레이션↔렌더 변환은 `np_app`의 Extract 단계에서만.

## 게임 루프

"Fix Your Timestep": **고정 틱(60Hz, `FIXED_DT`는 Fx 상수) 시뮬레이션 + 가변 렌더 + 보간**. 보간은 Extract에서 prev/curr 트랜스폼을 f32로 변환 후 lerp(렌더 측이므로 f32 OK — 시뮬레이션 상태는 무오염). spiral-of-death 방지 누적기 캡.

## 렌더러 (요약 — 상세 설계는 해당 마일스톤에서)

- 풀 렌더그래프 대신 패스 리스트(`Clear → Sprite → Text → Ui`) + 공유 FrameTargets. depth buffer와 Mat4를 처음부터 — 3D 확장 보험
- 스프라이트 인스턴싱 배칭: unit quad + per-instance 버퍼, 배치 키 = (pipeline, texture, blend), draw call 카운터 내장 → "1000 스프라이트 = 드로콜 1" 테스트 assert
- WGSL 핫 리로드 (notify, 실패 시 이전 파이프라인 유지)
- 헤드리스 골든 이미지 테스트: 오프스크린 렌더 → readback → 골든 PNG 비교 (CI: Linux=lavapipe, Windows=WARP, macOS=Metal)

## 물리 (고정소수점, 직접 구현, 4단계)

np_math만 의존, 100% headless. 레퍼런스: Box2D-Lite (고정소수점 이식).
- **P0** 충돌 감지: AABB/Circle, 균일 그리드 broadphase, raycast/overlap — 브루트포스 대조 property test
- **P1** SAT narrowphase, contact manifold, persistent contact ID
- **P2** Sequential impulse 솔버, 마찰/반발/warm starting — 10박스 스택 600틱 안정 + 3-OS 해시 일치
- **P3** 조인트, island/sleeping

## CI (M0부터, Mac 단독 개발의 생명줄)

- 3-OS 매트릭스: `fmt --check` / `clippy -D warnings` / `cargo test --workspace`
- **크로스플랫폼 결정론 잡**: 수학 연산 배터리 + 시뮬레이션 N틱 해시를 OS 간 비교 (아티팩트로 해시 출력 → 비교 스텝)
- 헤드리스 GPU 테스트: lavapipe/WARP/Metal, 골든 이미지 허용 오차 ±2/255
- 주간 cron `cargo update && cargo test` — 생태계 breaking change 조기 감지. 락파일 고정, 업그레이드는 전용 PR

## 마일스톤 로드맵 (하나씩 순서대로 — 각 단계 완료 후 다음 단계 착수)

| # | 내용 | Definition of Done |
|---|---|---|
| **M0** | **골격 + 창** (최소 병행 시작): workspace, CI 3-OS, CLAUDE.md, np_platform/np_gpu 최소(윈도우+클리어컬러) | 3-OS CI 그린, 헤드리스 클리어컬러 readback 테스트, 윈도우 열림/리사이즈/종료 |
| **M1** | **결정론 수학** np_math: Fx, FxVec2/FxRect, sqrt/sin/cos/atan2, PCG32 | 연산 배터리 3-OS 해시 일치 CI, f64 대조 오차 테스트, f32 금지 lint 적용 확인 |
| **M2** | **ECS 코어** np_ecs: Entity/SparseSet/World/Query/Resources/Events/Commands/Schedule | 헤드리스 시뮬레이션 600틱 3-OS 해시 일치, 단위 테스트(생성/삭제/generation/쿼리/커맨드 순서), 텍스트 출력 데모 |
| **M3** | **루프 + 화면**: 고정 타임스텝, np_input(TickInput), Extract, 최소 스프라이트 배처, Camera2D, **리플레이 기록/재생** | 바운싱 스프라이트 데모(ECS로 작성), 골든 이미지, 리플레이 재생 해시 일치 |
| **M4** | 렌더러 심화: 배칭/레이어/아틀라스, WGSL 핫 리로드, 통계 assert | "1000 스프라이트 = 드로콜 1" assert, 10k@60fps 로컬 확인 |
| **M5** | np_assets: AssetServer/Handle/핫 리로드 | generation 무효화 테스트, tempdir 핫 리로드 통합 테스트 |
| **M6** | 물리 P0–P1 (고정소수점) | property test, 물리 디버그 렌더 패스 |
| **M7** | 물리 P2 솔버 | 스택 안정 테스트, 3-OS 결정론 해시 |
| **M8** | 텍스트 + 오디오 | 텍스트 골든 테스트, 믹서 DSP 단위 테스트 |
| **M9** | **데모 게임** demos/demo_arena | np public API만 사용, 전 기능 사용, 리플레이 파일 공유 가능, 3-OS 빌드 |
| **M10+** | 락스텝/롤백 netcode 스파이크(월드 스냅샷), 씬 직렬화, 파티클, 3D 패스, 병렬 스케줄러 | 독립 PR 단위 |

## 바이브코딩 운영 규칙 (CLAUDE.md 골자)

- 전 크레이트 `#![forbid(unsafe_code)]`, workspace lints clippy `-D warnings`
- **np_math/np_physics에 clippy disallowed-types로 f32/f64 금지** — 결정론의 기계적 가드레일
- 시뮬레이션 코드에서 HashMap 순회/시스템 시간/IO 금지 (CLAUDE.md 명문화 + 리뷰 체크)
- 1 작업 = 1 크레이트 범위. 완료 전 `cargo test --workspace && cargo clippy --workspace -- -D warnings`
- 결정된 규약(좌표계: world Y-up·미터+PPU, Fx 포맷, 스테이지 순서, 의존 방향)을 CLAUDE.md에 누적 기록

## 지금 당장 할 일 = M0만

1. 루트 `Cargo.toml` workspace + `np_core`/`np_platform`/`np_gpu`/`np_app` 골격 (빈 lib + 문서 주석)
2. `CLAUDE.md` 초안 (위 규약)
3. `.github/workflows/ci.yml` 3-OS 매트릭스 (lavapipe/WARP 셋업 포함)
4. winit `ApplicationHandler` + `Arc<Window>` + wgpu 클리어컬러 윈도우
5. 헤드리스 readback 테스트 1개 → 커밋 → CI 그린 확인

**M0 완료를 확인받은 뒤 M1(결정론 수학)으로 진행한다. 한 번에 여러 마일스톤을 만들지 않는다.**

## 검증 방법

- 매 마일스톤 DoD에 자동화 테스트 포함 — `cargo test --workspace` 통과가 기준
- 결정론: 3-OS 해시 비교 CI 잡 + 리플레이 재생 일치 (M3부터 상시)
- 렌더링: 헤드리스 골든 이미지 (3-OS)
- 최종: M9 데모 게임이 public API만으로 플레이 가능 + 리플레이 파일이 다른 OS에서 동일 재생되면 코어 검증 완료
