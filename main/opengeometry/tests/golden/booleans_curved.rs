use crate::boolean_case::{boolean, every_operation, operands, stage, Operands};
use crate::fine_solids::cuboid_at;
use crate::fixtures::{at, fine, rectangle, standard};
use crate::kernel::{primitives, BooleanOp, BrepEnvelope, Frame3, GeometryError};
use crate::profiles::{arc_at, line, quarter_annulus, sector, split_quarter_annulus};
use crate::record::Failure;
use crate::runner::Case;
use std::f64::consts::{FRAC_PI_2, PI};

fn prism(
    name: &str,
    bottom: f64,
    outer: Vec<[f64; 2]>,
    height: f64,
) -> Result<BrepEnvelope, GeometryError> {
    primitives::linear_extrusion(
        name.into(),
        at([0.0, 0.0, bottom]),
        outer,
        Vec::new(),
        height,
        fine(),
    )
}

fn quarter(name: &str, inner: f64) -> Result<BrepEnvelope, GeometryError> {
    primitives::arc_edged_extrusion(
        name.into(),
        Frame3::IDENTITY,
        quarter_annulus(2.0, inner),
        3.0,
        fine(),
    )
}

fn curved_subtraction(name: &str, id: &str, pair: Operands) -> Case {
    boolean(
        &format!("booleans.curved.{name}"),
        id,
        BooleanOp::Subtraction,
        &pair,
    )
}

struct CurvedCut {
    name: &'static str,
    id: &'static str,
    pair: Operands,
}

fn cut(name: &'static str, id: &'static str, pair: Operands) -> CurvedCut {
    CurvedCut { name, id, pair }
}

fn ring_sectors() -> Vec<CurvedCut> {
    let ring = || {
        primitives::annular_cylinder("ring-host".into(), Frame3::IDENTITY, 1.9, 2.1, 3.0, fine())
    };
    let first = || prism("ring-opening", 0.5, sector(2.3, -0.1, 0.1), 2.0);
    let chained = operands(move || {
        let cut = stage(&ring()?, &first()?, BooleanOp::Subtraction, "ring-cut")?;
        let second = prism(
            "second-ring-opening",
            0.8,
            sector(2.3, FRAC_PI_2 - 0.1, FRAC_PI_2 + 0.1),
            1.3,
        )?;
        Ok((cut, second))
    });
    vec![
        cut(
            "ring-sector",
            "ring-cut",
            operands(move || Ok((ring()?, first()?))),
        ),
        cut("ring-sector-chained", "ring-cut-chained", chained),
    ]
}

fn arc_host_openings() -> Vec<CurvedCut> {
    let opening = || cuboid_at("opening", [1.1, 0.9, 0.5], [1.0, 0.35, 1.5]);
    let second = || cuboid_at("second-opening", [0.6, 1.3, 0.8], [0.45, 0.8, 1.2]);
    let chained = operands(move || {
        let cut = stage(
            &quarter("arc-host", 1.5)?,
            &opening()?,
            BooleanOp::Subtraction,
            "arc-cut",
        )?;
        Ok((cut, second()?))
    });
    let third = operands(move || {
        let cut = stage(
            &quarter("arc-host", 1.5)?,
            &opening()?,
            BooleanOp::Subtraction,
            "arc-cut",
        )?;
        let chained = stage(&cut, &second()?, BooleanOp::Subtraction, "arc-cut-chained")?;
        Ok((
            chained,
            cuboid_at("overlapping-opening", [1.4, 0.95, 0.2], [0.5, 0.4, 2.2])?,
        ))
    });
    let split_arcs = operands(|| {
        let host = primitives::arc_edged_extrusion(
            "split-arc-host".into(),
            Frame3::IDENTITY,
            split_quarter_annulus(),
            3.0,
            fine(),
        )?;
        Ok((
            host,
            cuboid_at("split-arc-opening", [1.1, 0.9, 0.5], [1.0, 0.35, 1.5])?,
        ))
    });
    vec![
        cut(
            "arc-host-opening",
            "arc-cut",
            operands(move || Ok((quarter("arc-host", 1.5)?, opening()?))),
        ),
        cut("arc-host-chained", "arc-cut-chained", chained),
        cut("arc-host-third", "arc-cut-third", third),
        cut("split-arc-provenance", "split-arc-cut", split_arcs),
    ]
}

fn cavities() -> Vec<CurvedCut> {
    let host = || quarter("curved-cavity-host", 1.0);
    let interior = || {
        prism(
            "curved-interior-cutter",
            1.0,
            rectangle([1.0, 1.0], [1.2, 1.2]),
            1.0,
        )
    };
    let splitter = || prism("curved-split-sector", -1.0, sector(3.0, 0.2, 0.3), 5.0);
    let other = || {
        prism(
            "curved-other-component-cutter",
            1.1,
            rectangle([1.55, 0.1], [1.67, 0.22]),
            0.8,
        )
    };
    let split_with_cavity = move || -> Result<BrepEnvelope, Failure> {
        let split = stage(
            &host()?,
            &splitter()?,
            BooleanOp::Subtraction,
            "curved-split",
        )?;
        stage(
            &split,
            &interior()?,
            BooleanOp::Subtraction,
            "curved-split-with-cavity",
        )
    };
    let split_then_cavity = operands(move || {
        let split = stage(
            &host()?,
            &splitter()?,
            BooleanOp::Subtraction,
            "curved-split",
        )?;
        Ok((split, interior()?))
    });
    let same_component = operands(move || {
        let cavity = stage(
            &host()?,
            &interior()?,
            BooleanOp::Subtraction,
            "curved-cavity",
        )?;
        Ok((cavity, other()?))
    });
    vec![
        cut(
            "internal-cavity",
            "curved-cavity",
            operands(move || Ok((host()?, interior()?))),
        ),
        cut(
            "split-sector",
            "curved-split",
            operands(move || Ok((host()?, splitter()?))),
        ),
        cut(
            "split-with-cavity",
            "curved-split-with-cavity",
            split_then_cavity,
        ),
        cut(
            "same-component-cavities",
            "curved-same-component-cavities",
            same_component,
        ),
        cut(
            "two-cavities",
            "curved-two-cavities",
            operands(move || Ok((split_with_cavity()?, other()?))),
        ),
    ]
}

fn split_caps() -> Vec<CurvedCut> {
    let host = || quarter("split-cap-arc-host", 1.5);
    let first = || prism("full-height-sector", -1.0, sector(3.0, 0.7, 0.9), 5.0);
    let second = operands(move || {
        let cut = stage(
            &host()?,
            &first()?,
            BooleanOp::Subtraction,
            "split-cap-first",
        )?;
        Ok((
            cut,
            prism("lower_cutout-sector", 0.5, sector(3.0, 0.2, 0.3), 1.5)?,
        ))
    });
    vec![
        cut(
            "split-cap-first",
            "split-cap-first",
            operands(move || Ok((host()?, first()?))),
        ),
        cut("split-cap-second", "split-cap-second", second),
    ]
}

fn radial(angle: f64, height: f64) -> Result<Frame3, GeometryError> {
    let (sin, cos) = angle.sin_cos();
    Frame3::from_axis(
        [2.55 * cos, 2.55 * sin, height],
        [cos, sin, 0.0],
        [-sin, cos, 0.0],
    )
}

fn arch(angle: f64) -> Result<BrepEnvelope, GeometryError> {
    let profile = vec![
        line([-0.45, 0.2], [0.45, 0.2]),
        line([0.45, 0.2], [0.45, 2.2]),
        arc_at([0.0, 2.2], 0.45, 0.0, std::f64::consts::PI),
        line([-0.45, 2.2], [-0.45, 0.2]),
    ];
    primitives::arc_edged_extrusion("arch".into(), radial(angle, 0.0)?, profile, 0.6, standard())
}

fn door(angle: f64, sill: f64) -> Result<BrepEnvelope, GeometryError> {
    let profile = vec![
        line([-0.45, sill], [0.45, sill]),
        line([0.45, sill], [0.45, 2.2]),
        arc_at([0.0, 2.2], 0.45, 0.0, std::f64::consts::PI),
        line([-0.45, 2.2], [-0.45, sill]),
    ];
    primitives::arc_edged_extrusion("door".into(), radial(angle, 0.0)?, profile, 0.6, standard())
}

fn arched_doors() -> Vec<Case> {
    let ring =
        || primitives::annular_cylinder("ring".into(), Frame3::IDENTITY, 2.7, 3.0, 3.0, standard());
    let wall = || {
        primitives::cuboid(
            "wall".into(),
            at([2.7, -2.0, 0.0]),
            [0.3, 4.0, 3.0],
            standard(),
        )
    };
    vec![
        curved_subtraction(
            "ring-arched-door",
            "arched-door",
            operands(move || Ok((ring()?, door(0.7, -0.1)?))),
        ),
        curved_subtraction(
            "ring-arched-door-seam",
            "arched-door-seam",
            operands(move || Ok((ring()?, door(0.0, -0.1)?))),
        ),
        curved_subtraction(
            "ring-arched-door-touching",
            "arched-door-touching",
            operands(move || Ok((ring()?, door(0.7, 0.0)?))),
        ),
        curved_subtraction(
            "wall-arched-door",
            "arched-wall-door",
            operands(move || Ok((wall()?, door(0.0, -0.1)?))),
        ),
    ]
}

fn ring_host() -> Result<BrepEnvelope, GeometryError> {
    primitives::annular_cylinder("ring".into(), Frame3::IDENTITY, 2.7, 3.0, 3.0, standard())
}

fn after_rect() -> crate::boolean_case::Built {
    let rectangle = primitives::linear_extrusion(
        "rectangle".into(),
        radial(0.0, 0.0)?,
        vec![[-0.45, 0.0], [0.45, 0.0], [0.45, 2.1], [-0.45, 2.1]],
        Vec::new(),
        0.6,
        standard(),
    )?;
    let cut = stage(
        &ring_host()?,
        &rectangle,
        BooleanOp::Subtraction,
        "rect-cut",
    )?;
    Ok((cut, arch(0.7)?))
}

#[test]
fn an_arch_cut_after_a_rectangular_door_keeps_closed_meshes() {
    use crate::kernel::{classify_point, PointClassification};
    use opengeometry_test_support::volume::estimate;

    let (host, opening) = after_rect().unwrap();
    let body = stage(&host, &opening, BooleanOp::Subtraction, "arched-after-rect").unwrap();
    let at_radius = |angle: f64, height: f64| {
        classify_point(&body, [2.85 * angle.cos(), 2.85 * angle.sin(), height]).unwrap()
    };
    assert_eq!(at_radius(0.0, 1.0), PointClassification::Outside);
    assert_eq!(at_radius(0.7, 2.5), PointClassification::Outside);
    assert_eq!(at_radius(0.7, 2.8), PointClassification::Inside);
    assert_eq!(at_radius(1.5, 1.0), PointClassification::Inside);
    let measured = estimate(&body, crate::mesh::VOLUME_DEFLECTION);
    assert!(
        measured.value > 0.0 && (measured.value - 15.347720499553892).abs() <= measured.error_bound
    );
    crate::mesh::check_closed_meshes(&body);
}

fn round_window() -> crate::boolean_case::Built {
    let round = primitives::cylinder("round".into(), radial(0.7, 1.5)?, 0.3, 0.6, standard())?;
    Ok((ring_host()?, round))
}

#[test]
fn ring_round_window_keeps_corner_normals_aligned() {
    let (host, opening) = round_window().unwrap();
    let body = stage(&host, &opening, BooleanOp::Subtraction, "round-window").unwrap();
    crate::mesh::check_corner_normals(&body);
}

#[test]
fn ring_arch_after_rectangle_keeps_corner_normals_aligned() {
    let (host, opening) = after_rect().unwrap();
    let body = stage(&host, &opening, BooleanOp::Subtraction, "arched-after-rect").unwrap();
    crate::mesh::check_corner_normals(&body);
}

fn arched_openings() -> Vec<Case> {
    let ring = ring_host;
    let after_rect = operands(after_rect);
    let wall = operands(|| {
        let wall = primitives::cuboid(
            "wall".into(),
            at([2.7, -2.0, 0.0]),
            [0.3, 4.0, 3.0],
            standard(),
        )?;
        Ok((wall, arch(0.0)?))
    });
    vec![
        curved_subtraction(
            "ring-arched-opening",
            "arched-cut",
            operands(move || Ok((ring()?, arch(0.7)?))),
        ),
        curved_subtraction(
            "ring-arched-seam",
            "arched-seam",
            operands(move || Ok((ring()?, arch(0.0)?))),
        ),
        curved_subtraction(
            "ring-arched-after-rectangle",
            "arched-after-rect",
            after_rect,
        ),
        curved_subtraction("wall-arched-opening", "arched-wall", wall),
        curved_subtraction("ring-round-window", "round-window", operands(round_window)),
    ]
}

fn d_shape(name: &str, inset: f64, bottom: f64) -> Result<BrepEnvelope, GeometryError> {
    let (far, straight) = (0.35 - inset, 0.325);
    let profile = vec![
        line([inset, inset], [straight, inset]),
        arc_at([straight, 0.175], 0.175 - inset, -FRAC_PI_2, PI),
        line([straight, far], [inset, far]),
        line([inset, far], [inset, inset]),
    ];
    primitives::arc_edged_extrusion(name.into(), at([0.0, 0.0, bottom]), profile, 0.4, fine())
}

fn prismatic_pairs() -> Vec<Case> {
    let block = || cuboid_at("block", [-0.5, -0.5, 0.0], [1.0, 1.0, 0.5]);
    let pan = operands(|| Ok((d_shape("pan", 0.0, 0.0)?, d_shape("inset", 0.03, 0.05)?)));
    let leg = operands(move || {
        let leg = primitives::cylinder("leg".into(), at([0.5, 0.0, -0.1]), 0.1, 0.7, fine())?;
        Ok((block()?, leg))
    });
    let pocket = operands(move || Ok((block()?, d_shape("pocket", 0.0, 0.3)?)));
    [
        every_operation("booleans.curved.prismatic.pan-inset", "pan-inset", &pan),
        every_operation(
            "booleans.curved.prismatic.block-side-leg",
            "block-leg",
            &leg,
        ),
        every_operation(
            "booleans.curved.prismatic.block-pocket",
            "block-pocket",
            &pocket,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) fn cases() -> Vec<Case> {
    [
        ring_sectors(),
        arc_host_openings(),
        cavities(),
        split_caps(),
    ]
    .into_iter()
    .flatten()
    .map(|fixture| curved_subtraction(fixture.name, fixture.id, fixture.pair))
    .chain(arched_openings())
    .chain(arched_doors())
    .chain(prismatic_pairs())
    .collect()
}

fn check_curved_cut(cuts: Vec<CurvedCut>, name: &str) {
    let fixture = cuts.into_iter().find(|cut| cut.name == name).unwrap();
    let (host, cutter) = (fixture.pair)().unwrap();
    let body = stage(&host, &cutter, BooleanOp::Subtraction, fixture.id).unwrap();
    crate::mesh::check_closed_meshes(&body);
}

#[test]
fn ring_sector_keeps_closed_meshes() {
    check_curved_cut(ring_sectors(), "ring-sector");
}

#[test]
fn ring_sector_chained_keeps_closed_meshes() {
    check_curved_cut(ring_sectors(), "ring-sector-chained");
}

#[test]
fn arc_host_opening_keeps_closed_meshes() {
    check_curved_cut(arc_host_openings(), "arc-host-opening");
}

#[test]
fn arc_host_chained_keeps_closed_meshes() {
    check_curved_cut(arc_host_openings(), "arc-host-chained");
}

#[test]
fn arc_host_third_keeps_closed_meshes() {
    check_curved_cut(arc_host_openings(), "arc-host-third");
}

#[test]
fn split_arc_provenance_keeps_closed_meshes() {
    check_curved_cut(arc_host_openings(), "split-arc-provenance");
}

#[test]
fn split_cap_first_keeps_closed_meshes() {
    check_curved_cut(split_caps(), "split-cap-first");
}

#[test]
fn split_cap_second_keeps_closed_meshes() {
    check_curved_cut(split_caps(), "split-cap-second");
}

#[test]
fn split_sector_keeps_closed_meshes() {
    check_curved_cut(cavities(), "split-sector");
}

#[test]
fn split_with_cavity_keeps_closed_meshes() {
    check_curved_cut(cavities(), "split-with-cavity");
}

#[test]
fn two_cavities_keep_closed_meshes() {
    check_curved_cut(cavities(), "two-cavities");
}
