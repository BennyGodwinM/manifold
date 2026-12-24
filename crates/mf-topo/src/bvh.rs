//! A tree of boxes, to find which of many boxes meet a region without looking
//! at all of them. Built from the list alone, so the same list gives the same
//! tree and the same answers, in index order, whatever the thread count.

use mf_math::Aabb3;

/// Most items of a leaf.
const LEAF: usize = 8;

#[derive(Debug, Clone)]
struct Node {
    bounds: Aabb3,
    /// Items `start..end` of the order for a leaf, else the two children.
    start: u32,
    end: u32,
    children: Option<[u32; 2]>,
}

/// A bounding-box tree over a list of boxes.
#[derive(Debug, Clone, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    boxes: Vec<Aabb3>,
}

impl Bvh {
    /// The tree of `boxes`; items are their indices.
    pub fn new(boxes: Vec<Aabb3>) -> Self {
        let n = u32::try_from(boxes.len()).unwrap_or(u32::MAX);
        let mut tree = Bvh {
            nodes: Vec::new(),
            order: (0..n).collect(),
            boxes,
        };
        if n > 0 {
            tree.split(0, n as usize);
            tree.nodes.shrink_to_fit();
        }
        tree
    }

    /// Number of boxes.
    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    /// Whether there are no boxes.
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// The box of all items (empty for none).
    pub fn bounds(&self) -> Aabb3 {
        self.nodes.first().map_or(Aabb3::EMPTY, |n| n.bounds)
    }

    fn split(&mut self, start: usize, end: usize) -> u32 {
        let items = &self.order[start..end];
        let bounds = items
            .iter()
            .fold(Aabb3::EMPTY, |b, &i| b.union(&self.boxes[i as usize]));
        let at = self.nodes.len() as u32;
        self.nodes.push(Node {
            bounds,
            start: start as u32,
            end: end as u32,
            children: None,
        });
        if end - start > LEAF {
            let size = bounds.max - bounds.min;
            let axis = if size.x >= size.y && size.x >= size.z {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            let boxes = &self.boxes;
            let key = |i: u32| {
                let b = &boxes[i as usize];
                b.min[axis] + b.max[axis]
            };
            let half = (end - start) / 2;
            self.order[start..end]
                .select_nth_unstable_by(half, |&a, &b| key(a).total_cmp(&key(b)).then(a.cmp(&b)));
            let left = self.split(start, start + half);
            let right = self.split(start + half, end);
            self.nodes[at as usize].children = Some([left, right]);
        }
        at
    }

    /// Appends to `out`, in increasing order, every item whose box `meets`
    /// accepts. `meets` must accept every box that holds one it accepts.
    pub fn visit(&self, meets: impl Fn(&Aabb3) -> bool, out: &mut Vec<usize>) {
        let from = out.len();
        let mut stack = Vec::with_capacity(64);
        if !self.nodes.is_empty() {
            stack.push(0u32);
        }
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if !meets(&node.bounds) {
                continue;
            }
            match node.children {
                Some(c) => stack.extend(c),
                None => out.extend(
                    self.order[node.start as usize..node.end as usize]
                        .iter()
                        .map(|&i| i as usize)
                        .filter(|&i| meets(&self.boxes[i])),
                ),
            }
        }
        out[from..].sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mf_math::DVec3;

    fn boxes(n: usize) -> Vec<Aabb3> {
        let mut x = 7u64;
        let mut next = move || {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (x >> 40) as f64 / f64::from(1u32 << 24)
        };
        (0..n)
            .map(|_| {
                let p = DVec3::new(next(), next(), next()) * 100.0;
                Aabb3::from_points([p, p + DVec3::new(next(), next(), next()) * 5.0])
            })
            .collect()
    }

    #[test]
    fn finds_what_looking_at_all_finds_whatever_the_thread() {
        let all = boxes(500);
        let trees: Vec<Bvh> = (0..8)
            .map(|_| {
                let all = all.clone();
                std::thread::spawn(move || Bvh::new(all))
            })
            .map(|t| t.join().unwrap_or_default())
            .collect();
        for query in boxes(100) {
            let want: Vec<usize> = (0..all.len())
                .filter(|&i| all[i].intersects(&query))
                .collect();
            for tree in &trees {
                let mut got = Vec::new();
                tree.visit(|b| b.intersects(&query), &mut got);
                assert_eq!(got, want);
                assert_eq!(tree.order, trees[0].order);
            }
        }
    }
}
