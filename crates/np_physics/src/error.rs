//! 물리 크레이트 에러 타입.

use core::fmt;

/// 물리 도형/query 생성 중 발생할 수 있는 검증 에러.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsError {
    /// 반지름은 0 이상이어야 한다.
    NegativeRadius,
    /// AABB 반폭/반높이는 0 이상이어야 한다.
    NegativeHalfExtent,
    /// 레이 방향 벡터가 0이다.
    ZeroRayDirection,
    /// 균일 그리드 셀 크기는 0보다 커야 한다.
    NonPositiveCellSize,
    /// Dynamic body 질량은 0보다 커야 한다.
    NonPositiveMass,
    /// 역질량은 0 이상이어야 한다.
    NegativeInverseMass,
    /// 같은 body id가 두 번 등록되었다.
    DuplicateBodyId,
    /// convex polygon은 정점이 최소 3개 필요하다.
    TooFewVertices,
    /// polygon에 0 길이 edge가 있다.
    DegenerateEdge,
    /// polygon 면적이 0이다.
    DegeneratePolygon,
    /// 정점들이 convex 순서가 아니다.
    NonConvexPolygon,
}

impl fmt::Display for PhysicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NegativeRadius => f.write_str("circle radius must be non-negative"),
            Self::NegativeHalfExtent => f.write_str("AABB half extents must be non-negative"),
            Self::ZeroRayDirection => f.write_str("ray direction must be non-zero"),
            Self::NonPositiveCellSize => f.write_str("uniform grid cell size must be positive"),
            Self::NonPositiveMass => f.write_str("dynamic body mass must be positive"),
            Self::NegativeInverseMass => f.write_str("inverse mass must be non-negative"),
            Self::DuplicateBodyId => f.write_str("duplicate body id"),
            Self::TooFewVertices => f.write_str("convex polygon requires at least 3 vertices"),
            Self::DegenerateEdge => f.write_str("polygon contains a zero-length edge"),
            Self::DegeneratePolygon => f.write_str("polygon area must be non-zero"),
            Self::NonConvexPolygon => f.write_str("polygon vertices must form a convex polygon"),
        }
    }
}

impl std::error::Error for PhysicsError {}
