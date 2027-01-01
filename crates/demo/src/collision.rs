//! Static triangles that stop an upright capsule.

use nalgebra_glm::{Vec3, vec3};

pub(crate) type Triangle = [Vec3; 3];

/// Triangles per leaf of the search tree.
const LEAF_SIZE: usize = 8;
/// A contact closer than this is not an overlap, so that resting shapes stay free.
const TOLERANCE: f32 = 0.001;
/// Steepest surface to stand on, as the vertical part of its normal: 45 degrees.
const WALKABLE: f32 = 0.7;

/// An upright capsule, described by its lowest point.
#[derive(Clone, Copy)]
pub(crate) struct Capsule {
    pub(crate) radius: f32,
    pub(crate) height: f32,
}

/// Where a falling capsule lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Landing {
    pub(crate) distance: f32,
    pub(crate) walkable: bool,
}

#[derive(Clone, Copy)]
struct Bounds {
    min: Vec3,
    max: Vec3,
}

impl Bounds {
    fn of<'a>(points: impl IntoIterator<Item = &'a Vec3>) -> Self {
        let empty = Self {
            min: Vec3::repeat(f32::INFINITY),
            max: Vec3::repeat(f32::NEG_INFINITY),
        };
        points.into_iter().fold(empty, |bounds, point| Self {
            min: bounds.min.inf(point),
            max: bounds.max.sup(point),
        })
    }

    fn overlaps(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.min[axis] <= other.max[axis] && self.max[axis] >= other.min[axis])
    }
}

struct Node {
    bounds: Bounds,
    /// Triangles below this node.
    start: usize,
    end: usize,
    /// Index of the second child; the first one directly follows its parent.
    /// Leaves have none.
    second: Option<usize>,
}

pub(crate) struct CollisionWorld {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

impl CollisionWorld {
    /// Returns `None` if there is nothing to collide with.
    pub(crate) fn new(mut triangles: Vec<Triangle>) -> Option<Self> {
        triangles.retain(|[a, b, c]| (b - a).cross(&(c - a)).norm_squared() > 1e-12);
        if triangles.is_empty() {
            return None;
        }
        let mut nodes = Vec::new();
        let count = triangles.len();
        build(&mut triangles, 0, count, &mut nodes);
        Some(Self { triangles, nodes })
    }

    /// Height of the lowest triangle corner.
    pub(crate) fn floor(&self) -> f32 {
        self.nodes[0].bounds.min.z
    }

    fn near(&self, bounds: &Bounds) -> Vec<&Triangle> {
        let mut found = Vec::new();
        let mut pending = vec![0];
        while let Some(index) = pending.pop() {
            let node = &self.nodes[index];
            if !node.bounds.overlaps(bounds) {
                continue;
            }
            if let Some(second) = node.second {
                pending.extend([index + 1, second]);
            } else {
                let candidates = self.triangles[node.start..node.end].iter();
                found.extend(candidates.filter(|triangle| Bounds::of(*triangle).overlaps(bounds)));
            }
        }
        found
    }

    /// Triangles the capsule could touch while descending from `feet` by `drop`.
    fn around(&self, capsule: Capsule, feet: Vec3, drop: f32) -> Vec<&Triangle> {
        let side = capsule.radius + 0.1;
        self.near(&Bounds {
            min: feet - vec3(side, side, drop + 0.1),
            max: feet + vec3(side, side, capsule.height + 0.1),
        })
    }

    /// Pushes an overlapping capsule out of the surrounding surfaces.
    pub(crate) fn resolve(&self, capsule: Capsule, mut feet: Vec3) -> Vec3 {
        let triangles = self.around(capsule, feet, 0.0);
        for _ in 0..8 {
            let deepest = triangles
                .iter()
                .map(|triangle| (capsule.offset(feet, triangle), *triangle))
                .min_by(|(a, _), (b, _)| a.norm_squared().total_cmp(&b.norm_squared()));
            let Some((offset, triangle)) = deepest else {
                break;
            };
            let distance = offset.norm();
            if distance >= capsule.radius - TOLERANCE {
                break;
            }
            let direction = if distance > 1e-5 {
                offset / distance
            } else {
                let [a, b, c] = triangle;
                (b - a).cross(&(c - a)).normalize()
            };
            feet += direction * (capsule.radius - distance);
        }
        feet
    }

    pub(crate) fn is_free(&self, capsule: Capsule, feet: Vec3) -> bool {
        let triangles = self.around(capsule, feet, 0.0);
        !triangles
            .iter()
            .any(|triangle| capsule.touches(feet, triangle))
    }

    /// Lowers the capsule by at most `max`, stopping at the first surface.
    pub(crate) fn land(&self, capsule: Capsule, feet: Vec3, max: f32) -> Option<Landing> {
        let triangles = self.around(capsule, feet, max);
        let hit = |distance: f32| {
            let feet = feet - Vec3::z() * distance;
            triangles
                .iter()
                .any(|triangle| capsule.touches(feet, triangle))
        };
        // Short enough not to jump over a surface.
        let stride = capsule.radius * 0.5;
        let (mut free, mut blocked) = (0.0, 0.0);
        while !hit(blocked) {
            if blocked >= max {
                return None;
            }
            free = blocked;
            blocked = (blocked + stride).min(max);
        }
        for _ in 0..10 {
            let middle = (free + blocked) * 0.5;
            if hit(middle) {
                blocked = middle;
            } else {
                free = middle;
            }
        }
        // The edge of a step counts as ground because its tread is level.
        let contact = feet - Vec3::z() * blocked;
        let walkable = triangles.iter().any(|triangle| {
            let [a, b, c] = triangle;
            let normal = (b - a).cross(&(c - a)).normalize();
            let offset = capsule.offset(contact, triangle);
            normal.z.abs() > WALKABLE
                && offset.z > 0.0
                && offset.norm() < capsule.radius + 2.0 * TOLERANCE
        });
        Some(Landing {
            distance: free,
            walkable,
        })
    }
}

impl Capsule {
    /// Shortest vector from the triangle to the capsule's axis.
    fn offset(&self, feet: Vec3, triangle: &Triangle) -> Vec3 {
        let low = feet + Vec3::z() * self.radius;
        let high = feet + Vec3::z() * (self.height - self.radius);
        segment_to_triangle(low, high, triangle)
    }

    fn touches(&self, feet: Vec3, triangle: &Triangle) -> bool {
        let reach = self.radius - TOLERANCE;
        self.offset(feet, triangle).norm_squared() < reach * reach
    }
}

fn build(triangles: &mut [Triangle], start: usize, end: usize, nodes: &mut Vec<Node>) {
    let bounds = Bounds::of(triangles[start..end].iter().flatten());
    let index = nodes.len();
    nodes.push(Node {
        bounds,
        start,
        end,
        second: None,
    });
    if end - start <= LEAF_SIZE {
        return;
    }
    let axis = (bounds.max - bounds.min).imax();
    let middle = start + (end - start) / 2;
    let center = |triangle: &Triangle| triangle.iter().map(|point| point[axis]).sum::<f32>();
    triangles[start..end]
        .select_nth_unstable_by(middle - start, |a, b| center(a).total_cmp(&center(b)));
    build(triangles, start, middle, nodes);
    nodes[index].second = Some(nodes.len());
    build(triangles, middle, end, nodes);
}

/// Shortest vector from the triangle to the segment; zero if they cross.
fn segment_to_triangle(p: Vec3, q: Vec3, triangle: &Triangle) -> Vec3 {
    let [a, b, c] = triangle;
    let normal = (b - a).cross(&(c - a));
    let (from, to) = (normal.dot(&(p - a)), normal.dot(&(q - a)));
    if from * to < 0.0 {
        let crossing = p + (q - p) * (from / (from - to));
        if (closest_on_triangle(crossing, triangle) - crossing).norm_squared() < 1e-10 {
            return Vec3::zeros();
        }
    }
    let ends = [p, q].map(|point| point - closest_on_triangle(point, triangle));
    let edges = [(a, b), (b, c), (c, a)].map(|(from, to)| between_segments(p, q, *from, *to));
    ends.into_iter()
        .chain(edges)
        .min_by(|a, b| a.norm_squared().total_cmp(&b.norm_squared()))
        .unwrap_or_default()
}

fn closest_on_triangle(point: Vec3, [a, b, c]: &Triangle) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, point - a);
    let (d1, d2) = (ab.dot(&ap), ac.dot(&ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return *a;
    }
    let bp = point - b;
    let (d3, d4) = (ab.dot(&bp), ac.dot(&bp));
    if d3 >= 0.0 && d4 <= d3 {
        return *b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = point - c;
    let (d5, d6) = (ab.dot(&cp), ac.dot(&cp));
    if d6 >= 0.0 && d5 <= d6 {
        return *c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let scale = 1.0 / (va + vb + vc);
    a + ab * (vb * scale) + ac * (vc * scale)
}

/// Shortest vector from segment `c`-`d` to segment `p`-`q`.
fn between_segments(p: Vec3, q: Vec3, c: Vec3, d: Vec3) -> Vec3 {
    let (u, v, w) = (q - p, d - c, p - c);
    let (uu, uv, vv) = (u.dot(&u), u.dot(&v), v.dot(&v));
    let (uw, vw) = (u.dot(&w), v.dot(&w));
    let determinant = uu * vv - uv * uv;
    let mut s = if determinant > 1e-9 {
        ((uv * vw - vv * uw) / determinant).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = ((uv * s + vw) / vv).clamp(0.0, 1.0);
    if uu > 1e-12 {
        s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    }
    (p + u * s) - (c + v * t)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const CAPSULE: Capsule = Capsule {
        radius: 0.35,
        height: 1.8,
    };

    /// Two triangles spanning a parallelogram.
    pub(crate) fn quad(origin: [f32; 3], u: [f32; 3], v: [f32; 3]) -> [Triangle; 2] {
        let (origin, u, v) = (Vec3::from(origin), Vec3::from(u), Vec3::from(v));
        let (a, b, c, d) = (origin, origin + u, origin + u + v, origin + v);
        [[a, b, c], [a, c, d]]
    }

    fn floor_and_wall() -> CollisionWorld {
        let mut triangles = quad([-10., -10., 0.], [20., 0., 0.], [0., 20., 0.]).to_vec();
        triangles.extend(quad([2., -10., 0.], [0., 20., 0.], [0., 0., 5.]));
        CollisionWorld::new(triangles).unwrap()
    }

    #[test]
    fn nothing_solid_gives_no_world() {
        assert!(CollisionWorld::new(Vec::new()).is_none());
        assert!(CollisionWorld::new(vec![[Vec3::zeros(); 3]]).is_none());
    }

    #[test]
    fn lands_on_the_floor() {
        let landing = floor_and_wall().land(CAPSULE, vec3(0., 0., 3.), 10.);
        let landing = landing.expect("there is a floor");
        assert!((landing.distance - 3.0).abs() < 0.01);
        assert!(landing.walkable);
    }

    #[test]
    fn does_not_land_out_of_reach() {
        let world = floor_and_wall();
        assert_eq!(world.land(CAPSULE, vec3(0., 0., 3.), 2.), None);
        assert_eq!(world.land(CAPSULE, vec3(50., 0., 3.), 10.), None);
    }

    #[test]
    fn pushes_out_of_walls_on_either_side() {
        let world = floor_and_wall();
        let left = world.resolve(CAPSULE, vec3(1.8, 0., 0.5));
        assert!((left.x - 1.65).abs() < 0.01);
        let right = world.resolve(CAPSULE, vec3(2.2, 0., 0.5));
        assert!((right.x - 2.35).abs() < 0.01);
        assert!(world.is_free(CAPSULE, left) && world.is_free(CAPSULE, right));
    }

    #[test]
    fn steep_slopes_are_not_walkable() {
        let slope = |rise| quad([-5., -5., 0.], [10., 0., rise], [0., 10., 0.]).to_vec();
        let land = |rise| {
            let world = CollisionWorld::new(slope(rise)).unwrap();
            world.land(CAPSULE, vec3(0., 0., rise), 2. * rise).unwrap()
        };
        assert!(land(6.0).walkable);
        assert!(!land(20.0).walkable);
    }

    #[test]
    fn measures_segments_against_triangles() {
        let triangle = [vec3(0., 0., 0.), vec3(4., 0., 0.), vec3(0., 4., 0.)];
        let distance = |p, q| segment_to_triangle(p, q, &triangle).norm();
        // Above the inside, beyond an edge, past a corner, and crossing.
        assert!((distance(vec3(1., 1., 2.), vec3(1., 1., 5.)) - 2.0).abs() < 1e-5);
        assert!((distance(vec3(1., -3., -1.), vec3(1., -3., 1.)) - 3.0).abs() < 1e-5);
        assert!((distance(vec3(7., -4., -1.), vec3(7., -4., 1.)) - 5.0).abs() < 1e-5);
        assert_eq!(distance(vec3(1., 1., -1.), vec3(1., 1., 1.)), 0.0);
    }

    #[test]
    fn the_search_tree_finds_every_triangle() {
        let mut triangles = Vec::new();
        for x in 0..40 {
            for y in 0..40 {
                triangles.extend(quad([x as f32, y as f32, 0.], [1., 0., 0.], [0., 1., 0.]));
            }
        }
        let world = CollisionWorld::new(triangles).unwrap();
        for (x, y) in [(0.5, 0.5), (39.5, 0.5), (20.2, 33.7), (39.5, 39.5)] {
            let landing = world.land(CAPSULE, vec3(x, y, 2.), 5.).unwrap();
            assert!((landing.distance - 2.0).abs() < 0.01);
        }
    }
}
