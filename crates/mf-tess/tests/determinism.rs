//! Output must not depend on the number of threads.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DVec3, Frame};
use mf_tess::{LodSet, tessellate_lods};

fn run(threads: usize, body: &mf_topo::Body) -> Vec<Vec<u8>> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        tessellate_lods(body, &LodSet::default())
            .unwrap()
            .iter()
            .map(mf_tess::Mesh::to_bytes)
            .collect()
    })
}

#[test]
fn one_and_eight_threads_agree_byte_for_byte() {
    let mut bodies = vec![
        round_holed(Frame::world(), DVec3::new(12.0, 9.0, 4.0), 3.0),
        square_holed(Frame::world()),
    ];
    bodies.extend((0..KINDS).map(|k| primitive(k, Frame::world(), 10.0, 0.4, 0.5)));
    for body in &bodies {
        let one = run(1, body);
        assert_eq!(one, run(8, body));
        assert_eq!(one, run(8, body));
    }
}
