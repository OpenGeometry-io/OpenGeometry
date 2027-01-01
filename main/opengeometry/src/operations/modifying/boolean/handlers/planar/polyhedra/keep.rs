use crate::brep::{FaceRole, Frame3, GeometryError};
use crate::geom2d::{signed_area2, Pt2, RingRegion};
use crate::math::{scale, Point3};
use crate::operations::modifying::boolean::handlers::planar::facets::coverage;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::query::{Classifier, PlaneSide, PointClassification};
use std::cell::Cell;

pub(super) struct Keeper {
    operation: BooleanOp,
    shared: Cell<bool>,
}

impl Keeper {
    pub(super) fn new(operation: BooleanOp) -> Self {
        Self {
            operation,
            shared: Cell::new(false),
        }
    }

    pub(super) fn host_side(&self) -> PlaneSide {
        if self.operation == BooleanOp::Union {
            PlaneSide::Above
        } else {
            PlaneSide::Below
        }
    }

    pub(super) fn host(&self, inside: bool) -> bool {
        inside == (self.operation == BooleanOp::Intersection)
    }

    pub(super) fn cutter(&self, [below, above]: [bool; 2]) -> bool {
        if self.operation == BooleanOp::Union {
            !below && !above
        } else {
            below && above
        }
    }

    pub(super) fn shares_volume_or_face(&self) -> bool {
        self.shared.get()
    }

    pub(super) fn note_overlap(&self, on_face: bool, other: &Classifier, position: Point3) {
        if !self.shared.get() {
            self.shared.set(
                on_face || matches!(other.classify(position), Ok(PointClassification::Inside)),
            );
        }
    }
}

pub(super) fn turns_cutter(operation: BooleanOp) -> bool {
    operation == BooleanOp::Subtraction
}

pub(super) fn cutter_frame(operation: BooleanOp, frame: Frame3) -> Frame3 {
    if !turns_cutter(operation) {
        return frame;
    }
    Frame3 {
        origin: frame.origin,
        x: frame.x,
        y: scale(frame.y, -1.0),
        z: scale(frame.z, -1.0),
    }
}

pub(super) fn piece_role(
    operation: BooleanOp,
    cutter: bool,
    region: &RingRegion,
    base: &[Vec<Pt2>],
    tolerance: f64,
) -> FaceRole {
    if operation == BooleanOp::Subtraction {
        return if cutter {
            FaceRole::Cut
        } else {
            FaceRole::Split
        };
    }
    let area = |rings: &[Vec<Pt2>]| {
        rings
            .iter()
            .map(|ring| signed_area2(ring).abs())
            .sum::<f64>()
    };
    let region_area = signed_area2(&region.outer).abs() - area(&region.holes);
    let base_area = signed_area2(&base[0]).abs() - area(&base[1..]);
    let perimeter = base
        .iter()
        .flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(a, b)| (b.x - a.x).hypot(b.z - a.z))
        })
        .sum::<f64>();
    if base_area - region_area <= tolerance * perimeter {
        FaceRole::Preserved
    } else {
        FaceRole::Split
    }
}

pub(super) fn open_boundary_gap(operation: BooleanOp, error: GeometryError) -> GeometryError {
    match error {
        GeometryError::InvalidTopology(message)
            if operation != BooleanOp::Subtraction
                && message == "layered planar Boolean has an open boundary" =>
        {
            coverage()
        }
        other => other,
    }
}
