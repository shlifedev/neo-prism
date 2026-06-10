//! f64 기준 대조 테스트 — **정확도** 검증 (결정론 검증은 determinism.rs).
//!
//! 이 파일은 f64를 기준값으로 쓰기 위해 float 금지 lint를 명시적으로 푼다.
//! 시뮬레이션 코드가 아니라 검증 코드이기 때문이며, 유일하게 허용되는 예외다.
#![allow(clippy::float_arithmetic, clippy::disallowed_types)]

use np_math::Fx;

const S: f64 = 4_294_967_296.0; // 2^32

/// f64 → Fx (테스트 전용 헬퍼; 라이브러리에는 의도적으로 없는 변환이다).
fn fx(v: f64) -> Fx {
    Fx::from_raw((v * S).round() as i64)
}

#[test]
fn fx_f64_roundtrip() {
    for v in [-12345.6789, -1.0, -0.5, 0.0, 0.25, 1.0, 98765.4321] {
        let diff = (fx(v).to_f64() - v).abs();
        assert!(diff < 1.0 / S, "roundtrip {v}: diff {diff}");
    }
}

#[test]
fn sqrt_matches_f64() {
    // 작은 값부터 제곱 안전 범위(≈4.6e4)의 제곱(≈2.1e9)까지
    let values = [
        0.0, 1e-6, 0.25, 0.5, 1.0, 2.0, 3.0, 10.0, 144.0, 12345.678, 46340.0, 2.147e9,
    ];
    for &v in &values {
        let got = fx(v).sqrt().to_f64();
        // 기준은 "양자화된 입력"의 sqrt — 알고리즘 오차만 측정한다
        // (작은 v는 Q32.32 양자화 자체가 상대 오차를 지배하기 때문).
        let want = fx(v).to_f64().sqrt();
        // isqrt 절사 오차 ≤ 1 raw + f64 변환 여유
        let tol = (4.0 / S).max(want * 1e-9);
        assert!(
            (got - want).abs() <= tol,
            "sqrt({v}): got {got}, want {want}"
        );
    }
}

#[test]
fn sin_cos_match_f64_over_sweep() {
    // -4π .. 4π 무리수 간격 스윕 (경계 정렬을 피하기 위해 소수 간격)
    let mut worst = 0.0_f64;
    let mut x = -4.0 * std::f64::consts::PI;
    while x < 4.0 * std::f64::consts::PI {
        let (s, c) = fx(x).sin_cos();
        let ds = (s.to_f64() - x.sin()).abs();
        let dc = (c.to_f64() - x.cos()).abs();
        worst = worst.max(ds).max(dc);
        assert!(ds < 1e-7, "sin({x}): diff {ds}");
        assert!(dc < 1e-7, "cos({x}): diff {dc}");
        x += 0.013_771;
    }
    // 참고용: 최악 오차가 비정상적으로 크지 않은지 (CORDIC 33회 기대치)
    assert!(worst < 5e-8, "worst trig error: {worst}");
}

#[test]
fn atan2_matches_f64_over_grid() {
    let coords = [
        -1000.0, -12.5, -1.0, -0.3, -1e-4, 1e-4, 0.3, 1.0, 12.5, 1000.0,
    ];
    for &y in &coords {
        for &x in &coords {
            let got = Fx::atan2(fx(y), fx(x)).to_f64();
            let want = y.atan2(x);
            let diff = (got - want).abs();
            assert!(diff < 1e-7, "atan2({y}, {x}): got {got}, want {want}");
        }
    }
}

#[test]
fn constants_match_f64() {
    assert!((Fx::PI.to_f64() - std::f64::consts::PI).abs() < 1.0 / S);
    assert!((Fx::TAU.to_f64() - std::f64::consts::TAU).abs() < 1.0 / S);
    assert!((Fx::HALF_PI.to_f64() - std::f64::consts::FRAC_PI_2).abs() < 1.0 / S);
    assert!((Fx::SQRT_2.to_f64() - std::f64::consts::SQRT_2).abs() < 1.0 / S);
}
