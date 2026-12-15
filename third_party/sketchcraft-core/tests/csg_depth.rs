//! A BSP that chains too deep is refused with an error, not left to overflow the stack.
use glam::DVec3;
use sketchcraft::csg::{boolean, set_max_depth, Op, Poly};

#[test]
fn a_chain_of_planes_deeper_than_the_cap_is_refused() {
    set_max_depth(40);
    let mut polys = Vec::new();
    for i in 0..200 {
        let z = i as f64 * 1e-2;
        polys.extend(Poly::new(vec![DVec3::new(0.0, 0.0, z), DVec3::new(1.0, 0.0, z + 1e-3), DVec3::new(0.0, 1.0, z + 2e-3)], None));
    }
    let other = vec![Poly::new(vec![DVec3::new(0.2, 0.2, -1.0), DVec3::new(0.4, 0.2, -1.0), DVec3::new(0.2, 0.4, -1.0)], None).unwrap()];
    let r = boolean(polys, other, Op::Union);
    let err = r.expect_err("too deep").to_string();
    assert!(err.contains("too tangled"), "{err}");
}
