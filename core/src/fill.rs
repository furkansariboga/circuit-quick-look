//! Cuts closed contours into trapezoids with horizontal bases, from top to
//! bottom. Works for holes, for outlines that touch or cross themselves, and for
//! holes that are joined to the outside by a slit.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Copy)]
pub struct Trapezoid {
    pub top: f64,
    pub bottom: f64,
    /// Left and right, at the top and then at the bottom.
    pub x: [f64; 4],
}

struct Edge {
    x0: f64,
    y0: f64,
    y1: f64,
    slope: f64,
    winding: i32,
}

impl Edge {
    fn at(&self, y: f64) -> f64 {
        self.x0 + (y - self.y0) * self.slope
    }
}

/// How much work one area may take. An ordinary large one needs 1 % of this.
const MAX_STEPS: usize = 400_000_000;

/// So often is `go_on` asked.
const STEPS_BETWEEN: usize = 1 << 20;

/// Returns false if the area was too complex, or if `go_on` said so. Then it is not complete.
pub fn fill(contours: &[Vec<[f64; 2]>], rule: Rule, go_on: &mut dyn FnMut() -> bool, out: &mut dyn FnMut(Trapezoid)) -> bool {
    let mut edges = Vec::new();
    for c in contours {
        for (i, &a) in c.iter().enumerate() {
            let b = c[(i + 1) % c.len()];
            let (p, q, winding) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
            if q[1] - p[1] > 1e-9 {
                edges.push(Edge { x0: p[0], y0: p[1], y1: q[1], slope: (q[0] - p[0]) / (q[1] - p[1]), winding });
            }
        }
    }
    edges.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut levels: Vec<f64> = edges.iter().flat_map(|e| [e.y0, e.y1]).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| *a - *b <= 1e-9);

    let emit = |edges: &[Edge], l: u32, r: u32, top: f64, bottom: f64, out: &mut dyn FnMut(Trapezoid)| {
        let (l, r) = (&edges[l as usize], &edges[r as usize]);
        let x = [l.at(top), r.at(top), l.at(bottom), r.at(bottom)];
        if x[1] - x[0] > 1e-9 || x[3] - x[2] > 1e-9 {
            out(Trapezoid { top, bottom, x });
        }
    };
    let mut active: Vec<(f64, u32)> = Vec::new(); // x in the middle of the slab
    let mut spans: Vec<(u32, u32, f64)> = Vec::new(); // left, right, top
    let mut fresh: Vec<(u32, u32, f64)> = Vec::new();
    let (mut added, mut steps, mut asked) = (0, 0usize, 0usize);
    let mut top = match levels.first() {
        Some(&y) => y,
        None => return true,
    };
    let mut level = 1;
    while level < levels.len() {
        let mut bottom = levels[level];
        let near = top + 1e-9;
        active.retain(|&(_, e)| edges[e as usize].y1 > near);
        let known = active.len();
        while added < edges.len() && edges[added].y0 <= near {
            if edges[added].y1 > near {
                active.push((0.0, added as u32));
            }
            added += 1;
        }
        steps += active.len() + 1;
        if steps > MAX_STEPS {
            return false;
        }
        if steps - asked > STEPS_BETWEEN {
            asked = steps;
            if !go_on() {
                return false;
            }
        }
        // In the right order just below the top...
        for a in &mut active {
            a.0 = edges[a.1 as usize].at(top);
        }
        let before = |a: &(f64, u32), b: &(f64, u32)| {
            if (a.0 - b.0).abs() > 1e-9 {
                a.0 < b.0
            } else {
                edges[a.1 as usize].slope < edges[b.1 as usize].slope
            }
        };
        // Many new edges in any order would take too long one by one.
        if active.len() - known > 32 {
            active.sort_by(|a, b| a.0.total_cmp(&b.0).then(edges[a.1 as usize].slope.total_cmp(&edges[b.1 as usize].slope)));
        }
        for i in 1..active.len() {
            if steps > MAX_STEPS {
                return false;
            }
            let mut k = i;
            while k > 0 && before(&active[k], &active[k - 1]) {
                active.swap(k, k - 1);
                k -= 1;
                steps += 1;
            }
        }
        // ... and it must stay so until the bottom. Otherwise end where two cross.
        for w in active.windows(2) {
            let (a, b) = (&edges[w[0].1 as usize], &edges[w[1].1 as usize]);
            if a.at(bottom) - b.at(bottom) > 1e-7 {
                let y = top + (b.at(top) - a.at(top)).max(0.0) / (a.slope - b.slope);
                bottom = bottom.min(y.max(top + 1e-6));
            }
        }
        fresh.clear();
        let (mut winding, mut left) = (0i32, 0u32);
        for &(_, e) in &active {
            let was = winding;
            winding += edges[e as usize].winding;
            let inside = |w: i32| if rule == Rule::NonZero { w != 0 } else { w & 1 != 0 };
            if !inside(was) && inside(winding) {
                left = e;
            } else if inside(was) && !inside(winding) {
                fresh.push((left, e, top));
            }
        }
        // Areas between the same two edges go on; the others end here. Both lists
        // are from left to right.
        let mut k = 0;
        for &(l, r, start) in &spans {
            let same = (k..fresh.len()).find(|&n| fresh[n].0 == l && fresh[n].1 == r).filter(|&n| n - k < 64);
            match same {
                Some(n) => {
                    fresh[n].2 = start;
                    steps += n - k;
                    k = n + 1;
                }
                None => {
                    steps += fresh.len() - k;
                    emit(&edges, l, r, start, top, out);
                }
            }
        }
        std::mem::swap(&mut spans, &mut fresh);
        if bottom >= levels[level] {
            level += 1;
        }
        top = bottom;
    }
    for &(l, r, start) in &spans {
        emit(&edges, l, r, start, top, out);
    }
    true
}
