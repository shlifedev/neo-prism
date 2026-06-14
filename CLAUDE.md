# neo-prism

결정론적(deterministic) ECS 게임엔진 + ECS 프레임워크. Rust, 데스크톱 Win/macOS/Linux.
게임은 이 엔진 위에서 ECS로 작성된다. 시뮬레이션은 크로스플랫폼 락스텝 멀티플레이가 가능하도록
OS/CPU와 무관하게 비트 단위로 동일해야 한다.

- 전체 로드맵: `docs/PLAN.md` (M0–M10+)
- 진행 방식: **마일스톤 하나씩 순서대로.** 한 번에 여러 마일스톤을 만들지 않는다.
- 현재 상태: M7 완료.
  - np_physics: AABB/Circle/ConvexPolygon, SAT narrowphase, contact manifold/persistent contact id.
  - UniformGrid broadphase, overlap/raycast query, 브루트포스 대조 property test.
  - Sequential impulse solver, 마찰/반발, warm starting cache.
  - 10박스 스택 600틱 안정 테스트, 솔버 결정론 골든 해시.
  - demo_physics: 물리 스택 데모, 60프레임 스모크 통과.
  - demo_physics_many: 1500개 동적 물리/ECS 엔티티 스트레스 데모, 클릭 버튼으로 100개씩 추가 가능, 60프레임 스모크 통과.
  CI는 아직 미실행: 원격 푸시 시 3-OS 매트릭스가 자동 실행된다.
- 다음: M8 (텍스트 + 오디오)

## 불변 규약 (위반 금지)

### 결정론
- 시뮬레이션 크레이트(추후 np_math, np_physics, np_ecs 상태)에서 **f32/f64 금지** — `Fx`(Q32.32 고정소수점)만 사용
- 시뮬레이션에서 **HashMap/HashSet 순회 금지** (해시 시드가 프로세스마다 달라 순서가 비결정적) — Vec/BTreeMap 사용
- 시뮬레이션에서 시스템 시간/스레드/IO/환경변수 접근 금지 — 입력은 오직 `TickInput`으로
- RNG는 자체 PCG32, 시드는 시뮬레이션 상태의 일부

### 의존 방향 (단방향, 비순환)
- np_render는 ECS를 모른다 — `FrameData`(f32 draw list)를 입력받는 함수형 인터페이스
- np_physics는 np_math만 의존 (OS/IO 무접촉, 100% headless)
- **winit 타입은 np_platform 밖으로, wgpu 타입은 np_gpu 밖으로 새지 않는다.**
  크레이트 간 윈도우 통화(currency)는 `raw-window-handle` 트레이트뿐이다.
- 시뮬레이션(Fx) → 렌더(f32) 변환은 np_app의 Extract 단계에서만

### 코드 규칙
- 전 크레이트 `unsafe_code = "forbid"` (workspace lints로 강제)
- 라이브러리 코드에서 `unwrap`/`panic!` 금지 — thiserror 에러 enum으로 전파. 불변식 위반은 `debug_assert!`
- 외부 크레이트 버전은 루트 Cargo.toml `workspace.dependencies`에서만 핀. 업그레이드는 전용 PR로만 (Cargo.lock 커밋됨)
- 모든 public API에 rustdoc (`missing_docs = warn` + CI `-D warnings`)
- 각 크레이트 lib.rs 상단에 "이 크레이트의 책임 / 절대 의존하면 안 되는 것"을 문서 주석으로 명시

## 좌표/단위 규약 (결정 시 여기에 누적 기록)
- World: Y-up, 미터 단위 (`pixels_per_unit`은 렌더 설정) — M3에서 적용
- `Fx` = Q32.32 (i64 기반), 산술은 `fixed` 크레이트, 초월함수(sqrt=isqrt, sin/cos/atan2=CORDIC 33회)는 자체 구현 (np_math)
- 제곱 안전 범위: 좌표 |값| ≤ 46340 (length/dot이 오버플로하지 않는 한계) — 월드 설계 시 준수
- np_math의 골든 해시(tests/determinism.rs GOLDEN)는 수학 동작의 의도적 변경 시에만 갱신, 커밋 메시지에 사유 명시

## 검증 (작업 완료 선언 전 필수)

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

- 데모 스모크: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_window` (60프레임 후 자동 종료)
- 물리 데모 스모크: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_physics`
- 대규모 물리 데모 스모크: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_physics_many`
- 대규모 물리 성능 확인: `cargo run --release -p demo_physics_many`
- CI: 3-OS 매트릭스에서 헤드리스 GPU 테스트 실행 (Linux=lavapipe, Windows=WARP, macOS=Metal)

## 크레이트 맵

| 크레이트 | 책임 | 비고 |
|---|---|---|
| np_core | 공통 기반 타입 | 현재 빈 골격 (Entity는 np_ecs에 둠 — 플랜에서 변경) |
| np_math | 결정론 수학: Fx(Q32.32)/FxVec2/FxRect/Pcg32/CORDIC | f32/f64 금지 (clippy.toml + deny(float_arithmetic)) |
| np_ecs | 자작 ECS: Entity/SparseSet/World/Query/Commands/Events/Schedule | 쿼리는 콜백 방식(for_each), 첫 파라미터가 드라이버. 구조 변경은 Commands로 |
| np_input | TickInput/ButtonSet/InputState/Replay | OS/시간/IO 무접촉, 틱별 입력 기록/재생 |
| np_platform | winit 래퍼 (윈도우/이벤트 루프) | winit 타입 비유출 |
| np_gpu | wgpu 래퍼 (디바이스/서피스/오프스크린 readback/스프라이트 제출) | wgpu 타입 비유출 |
| np_render | FrameData/Camera2D/스프라이트 배칭/RenderStats | ECS 무의존, f32 렌더 데이터 |
| np_assets | AssetServer/Handle/파일 핫 리로드 | generation 무효화, notify 기반 reload |
| np_physics | 고정소수점 2D 물리: 충돌/SAT/broadphase/query/debug lines/sequential impulse | np_math만 의존, f32/f64 금지 |
| np_app | 실행 루프 배선 (platform + gpu + fixed tick + extract) | `NP_EXIT_AFTER_FRAMES` 지원 |
| np | 우산 크레이트 + prelude | 게임은 이것만 의존 |
| demos/* | 실행 데모 | np public API만 사용 — API 품질의 리트머스 |
