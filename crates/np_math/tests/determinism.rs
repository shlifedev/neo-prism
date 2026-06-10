//! 연산 배터리 골든 해시 — **크로스플랫폼 결정론** 증명.
//!
//! PCG32가 주도하는 대량의 Fx/FxVec2 연산 결과의 raw 비트를 FNV-1a로 접어
//! 단일 해시를 만들고, 미리 기록된 골든 상수와 비교한다.
//! 이 테스트가 macOS(arm64)/Linux(x86_64)/Windows(x86_64) CI에서 모두 통과하면
//! 시뮬레이션 수학이 플랫폼/아키텍처와 무관하게 비트 단위로 동일함이 증명된다.
//!
//! 골든 값이 바뀌는 것은 수학 동작의 의도적 변경뿐이어야 하며, 그 경우
//! 커밋 메시지에 변경 사유를 명시하고 이 상수를 갱신한다.

use np_math::{Fx, FxRect, FxVec2, Pcg32};

/// FNV-1a 64-bit.
struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write_i64(&mut self, v: i64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    fn write_fx(&mut self, v: Fx) {
        self.write_i64(v.to_raw());
    }

    fn write_vec(&mut self, v: FxVec2) {
        self.write_fx(v.x);
        self.write_fx(v.y);
    }
}

/// 이 머신(macOS arm64)에서 생성된 골든 해시. 모든 플랫폼에서 동일해야 한다.
const GOLDEN: u64 = 0x25fa_025e_bbf0_50ba;

#[test]
fn op_battery_hash_matches_golden() {
    let mut h = Hasher::new();
    let mut rng = Pcg32::new(0x4E45_4F50_5249_534D, 2026); // "NEOPRISM"

    for round in 0..10_000_i64 {
        // 좌표 범위는 제곱 안전 영역(±16384) 안에서 뽑는다
        let span = Fx::from_int(16_384);
        let a = rng.next_fx_range(-span, span);
        let b = rng.next_fx_range(-span, span);
        let t = rng.next_fx_unit();

        // 스칼라 연산
        h.write_fx(a + b);
        h.write_fx(a - b);
        h.write_fx(a * t);
        let safe_div = b.abs().max(Fx::EPSILON);
        h.write_fx(a / safe_div);
        h.write_fx(a.abs().sqrt());
        h.write_fx(a.lerp(b, t));
        h.write_fx(a.rem_euclid(Fx::TAU));

        // 삼각함수 (각도로 재해석)
        let angle = a.rem_euclid(Fx::TAU);
        let (s, c) = angle.sin_cos();
        h.write_fx(s);
        h.write_fx(c);
        h.write_fx(Fx::atan2(b, a.abs().max(Fx::EPSILON)));

        // 벡터 연산
        let u = FxVec2::new(a, b);
        let w = FxVec2::new(b, t);
        h.write_fx(u.dot(w));
        h.write_fx(u.perp_dot(w));
        h.write_fx(u.length());
        h.write_vec(u.normalize_or_zero());
        h.write_vec(u.rotate(angle));
        h.write_vec(u.lerp(w, t));

        // 사각형 연산
        let r1 = FxRect::from_center_half_extents(u, FxVec2::splat(t + Fx::ONE));
        let r2 = FxRect::from_center_half_extents(w, FxVec2::splat(Fx::ONE));
        h.write_i64(i64::from(r1.intersects(r2)));
        h.write_i64(i64::from(r1.contains_point(w)));
        h.write_vec(r1.union(r2).center());

        // RNG 자체의 정수 경로
        h.write_i64(i64::from(rng.next_below(1000)));
        h.write_i64(round);
    }

    let actual = h.0;
    assert_eq!(
        actual, GOLDEN,
        "결정론 해시 불일치! actual = {actual:#018x} — 수학 동작이 변했거나 플랫폼 간 불일치다",
    );
}
