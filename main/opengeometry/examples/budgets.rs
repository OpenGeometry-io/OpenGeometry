use opengeometry::brep::{BodyType, BrepEnvelope};
use opengeometry::operations::modifying::boolean::{boolean_brep_outcome_with_handlers, BooleanOp};
use opengeometry::query::validity;
use serde_json::Value;
use std::error::Error;
use std::time::{Duration, Instant};

const ROTATED_BOX_UNION: &str =
    include_str!("../tests/fixtures/cases/boolean-matrix/rotated-box-union.json");
const ROTATED_BOX_UNION_BOUND: Duration = Duration::from_secs(2);

fn main() -> Result<(), Box<dyn Error>> {
    let fixture: Value = serde_json::from_str(ROTATED_BOX_UNION)?;
    let a: BrepEnvelope = serde_json::from_value(fixture["a"].clone())?;
    let b: BrepEnvelope = serde_json::from_value(fixture["b"].clone())?;
    let started = Instant::now();
    let (result, _) = boolean_brep_outcome_with_handlers(
        &a,
        &b,
        BooleanOp::Union,
        "budgets-rotated-box-union".into(),
    );
    let elapsed = started.elapsed();
    println!(
        "rotated-box union: {} ms against a bound of {} ms",
        elapsed.as_secs_f64() * 1000.0,
        ROTATED_BOX_UNION_BOUND.as_millis()
    );
    let body = validity(&result?.brep);
    if !body.valid || !body.closed || body.body_type != Some(BodyType::Solid) {
        return Err("the rotated-box union did not produce a valid closed solid".into());
    }
    if elapsed >= ROTATED_BOX_UNION_BOUND {
        return Err("the rotated-box union exceeded its time budget".into());
    }
    Ok(())
}
