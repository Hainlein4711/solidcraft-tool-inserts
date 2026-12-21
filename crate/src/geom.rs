//! Vector maths, faces and edges as the host lists them, and the frames the tools sketch in.

use serde_json::Value;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled to length 1, or `None` for a (nearly) zero or non-finite vector.
pub fn unit(a: V3) -> Option<V3> {
    let l = len(a);
    if l.is_finite() && l > 1e-12 {
        Some(scale(a, 1.0 / l))
    } else {
        None
    }
}

/// Two directions along one line (same or opposite way), within about 0.003°.
pub fn parallel(a: V3, b: V3) -> bool {
    match (unit(a), unit(b)) {
        (Some(a), Some(b)) => dot(a, b).abs() >= 1.0 - 1e-9,
        _ => false,
    }
}

/// `p` moved along `n` (unit) onto the plane through `origin` with normal `n`.
pub fn project(p: V3, origin: V3, n: V3) -> V3 {
    sub(p, scale(n, dot(sub(p, origin), n)))
}

/// `v` turned by `deg` degrees about the unit axis `n`, for `v` square to `n`.
pub fn turn(v: V3, n: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    add(scale(v, c), scale(cross(n, v), s))
}

/// A 3-vector from JSON `[x, y, z]` with finite numbers.
pub fn vec3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let x = a.first()?.as_f64()?;
    let y = a.get(1)?.as_f64()?;
    let z = a.get(2)?.as_f64()?;
    [x, y, z].iter().all(|c| c.is_finite()).then_some([x, y, z])
}

/// The plane of a sketch from `sketch.inspect`'s `world_plane`: origin and unit normal x × y.
pub fn sketch_plane(inspect: &Value) -> Option<(V3, V3)> {
    let p = inspect.get("world_plane")?;
    let origin = vec3(p.get("origin"))?;
    let x = vec3(p.get("x_dir"))?;
    let y = vec3(p.get("y_dir"))?;
    Some((origin, unit(cross(x, y))?))
}

/// The profile indices a sketch has, from `sketch.inspect`.
pub fn profile_indices(inspect: &Value) -> Vec<u64> {
    inspect
        .get("profiles")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|p| p.get("index")?.as_u64()).collect())
        .unwrap_or_default()
}

/// One face from `model.faces`. `normal` is the unit outward normal of a flat face, else `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub index: u64,
    pub point: V3,
    pub normal: Option<V3>,
}

impl Face {
    /// Whether `p` lies on this face's plane (flat faces only), within `tol` mm.
    pub fn plane_holds(&self, p: V3, tol: f64) -> bool {
        self.normal
            .is_some_and(|n| dot(sub(p, self.point), n).abs() <= tol)
    }
}

pub fn faces(reply: &Value) -> Vec<Face> {
    reply
        .get("faces")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let index = f.get("index")?.as_u64()?;
                    let point = vec3(f.get("point")).or_else(|| vec3(f.get("centroid")))?;
                    let flat = f.get("surface_type").and_then(Value::as_str) == Some("plane");
                    let normal = if flat {
                        vec3(f.get("plane_normal")).and_then(unit)
                    } else {
                        None
                    };
                    Some(Face {
                        index,
                        point,
                        normal,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The face to cut into when a body, not a face, is picked: of the flat faces parallel to the
/// sketch, those facing up (the sketch normal turned to point up, or the normal itself for an
/// upright sketch), the one farthest that way: a tray's top.
pub fn rim_for_body(faces: &[Face], sketch_normal: V3) -> Option<&Face> {
    let up = if sketch_normal[2] < -1e-9 {
        scale(sketch_normal, -1.0)
    } else {
        sketch_normal
    };
    faces
        .iter()
        .filter(|f| {
            f.normal
                .is_some_and(|n| parallel(n, up) && dot(n, up) > 0.0)
        })
        .max_by(|a, b| dot(a.point, up).total_cmp(&dot(b.point, up)))
}

/// One edge from `model.edges`.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub index: u64,
    pub start: V3,
    pub mid: V3,
    pub end: V3,
}

pub fn edges(reply: &Value) -> Vec<Edge> {
    reply
        .get("edges")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    Some(Edge {
                        index: e.get("index")?.as_u64()?,
                        start: vec3(e.get("start"))?,
                        mid: vec3(e.get("mid"))?,
                        end: vec3(e.get("end"))?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The centre of the circle through three points, or `None` when they are (nearly) on a line.
pub fn circumcenter(a: V3, b: V3, c: V3) -> Option<V3> {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if !(nn.is_finite() && nn > 1e-18 * dot(ab, ab).max(1e-12) * dot(ac, ac).max(1e-12)) {
        return None;
    }
    let t = add(
        scale(cross(n, ab), dot(ac, ac)),
        scale(cross(ac, n), dot(ab, ab)),
    );
    Some(add(a, scale(t, 0.5 / nn)))
}

/// The edge's direction at `p`, square to `rim_normal`: a straight edge's own direction, a
/// circular edge's tangent at `p` (the circle through its start, middle and end; a closed one
/// through its start and middle, which are opposite).
pub fn edge_tangent(e: &Edge, p: V3, rim_normal: V3) -> Option<V3> {
    let closed = len(sub(e.end, e.start)) < 1e-6;
    let t = if closed {
        let c = scale(add(e.start, e.mid), 0.5);
        cross(rim_normal, sub(p, c))
    } else {
        match circumcenter(e.start, e.mid, e.end) {
            None => sub(e.end, e.start),
            Some(c) => {
                let axis = cross(sub(e.mid, e.start), sub(e.end, e.start));
                cross(axis, sub(p, c))
            }
        }
    };
    unit(sub(t, scale(rim_normal, dot(t, rim_normal))))
}

/// A sketch x direction on a face with unit normal `n`: world X laid onto the face, or world Y
/// where the face is square to X.
pub fn face_x(n: V3) -> Option<V3> {
    let flat = |a: V3| unit(sub(a, scale(n, dot(a, n))));
    if n[0].abs() < 1.0 - 1e-6 {
        flat([1.0, 0.0, 0.0])
    } else {
        flat([0.0, 1.0, 0.0])
    }
}

/// How thick a body is below a face: the farthest bounding-box corner behind the plane through
/// `rim` with outward normal `m`. An upper bound for a slanted face, exact for an aligned one.
pub fn thickness_below(corners: &[V3], rim: V3, m: V3) -> f64 {
    corners
        .iter()
        .map(|c| dot(sub(rim, *c), m))
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn close(a: V3, b: V3) -> bool {
        len(sub(a, b)) < 1e-9
    }

    #[test]
    fn vector_basics() {
        assert_eq!(cross([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(unit([0.0, 0.0, 0.0]), None);
        assert!(close(unit([0.0, 3.0, 4.0]).unwrap(), [0.0, 0.6, 0.8]));
        assert!(parallel([0.0, 0.0, 2.0], [0.0, 0.0, -1.0]));
        assert!(!parallel([0.0, 0.01, 1.0], [0.0, 0.0, 1.0]));
        assert!(!parallel([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        assert!(close(
            project([3.0, 4.0, 7.0], [0.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
            [3.0, 4.0, 20.0]
        ));
        assert!(close(
            turn([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 90.0),
            [0.0, 1.0, 0.0]
        ));
    }

    #[test]
    fn vec3_refuses_bad_values() {
        assert_eq!(vec3(Some(&json!([1, 2, 3]))), Some([1.0, 2.0, 3.0]));
        assert_eq!(vec3(Some(&json!([1, 2]))), None);
        assert_eq!(vec3(Some(&json!([1, "a", 3]))), None);
        assert_eq!(vec3(Some(&json!({"x": 1}))), None);
        assert_eq!(vec3(None), None);
    }

    #[test]
    fn sketch_plane_normal_is_x_cross_y() {
        let i =
            json!({"world_plane": {"origin": [0, 0, 5], "x_dir": [0, 1, 0], "y_dir": [1, 0, 0]}});
        assert_eq!(sketch_plane(&i), Some(([0.0, 0.0, 5.0], [0.0, 0.0, -1.0])));
        assert_eq!(sketch_plane(&json!({})), None);
        let p = json!({"profiles": [{"index": 0}, {"index": 2}, {"x": 1}]});
        assert_eq!(profile_indices(&p), vec![0, 2]);
        assert!(profile_indices(&json!({"profiles": 1})).is_empty());
    }

    fn tray_faces() -> Vec<Face> {
        faces(&json!({"faces": [
            {"index": 0, "point": [5, 5, 20], "plane_normal": [0, 0, 1], "surface_type": "plane"},
            {"index": 1, "point": [5, 70, 10], "plane_normal": [0, 1, 0], "surface_type": "plane"},
            {"index": 2, "point": [5, 5, 10], "plane_normal": [0, 0, 1], "surface_type": "plane"},
            {"index": 3, "point": [5, 5, 0], "plane_normal": [0, 0, -1], "surface_type": "plane"},
            {"index": 4, "point": [9, 9, 9], "surface_type": "cylinder"}
        ]}))
    }

    #[test]
    fn faces_are_read_with_normals_for_flat_ones() {
        let f = tray_faces();
        assert_eq!(f.len(), 5);
        assert_eq!(f[4].normal, None);
        assert!(f[0].plane_holds([100.0, -3.0, 20.0], 1e-6));
        assert!(!f[0].plane_holds([100.0, -3.0, 19.0], 1e-6));
        assert!(!f[4].plane_holds([9.0, 9.0, 9.0], 1e-6));
    }

    #[test]
    fn the_rim_of_a_body_is_its_top_whichever_way_the_sketch_faces() {
        let f = tray_faces();
        assert_eq!(rim_for_body(&f, [0.0, 0.0, 1.0]).map(|f| f.index), Some(0));
        assert_eq!(rim_for_body(&f, [0.0, 0.0, -1.0]).map(|f| f.index), Some(0));
        assert_eq!(rim_for_body(&f, [0.0, 1.0, 0.0]).map(|f| f.index), Some(1));
        assert_eq!(rim_for_body(&f, [1.0, 0.0, 0.0]), None);
    }

    #[test]
    fn circumcenter_of_a_right_triangle_is_the_hypotenuse_middle() {
        let c = circumcenter([0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 3.0, 0.0]).unwrap();
        assert!(close(c, [2.0, 1.5, 0.0]));
        assert_eq!(
            circumcenter([0.0; 3], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]),
            None
        );
    }

    #[test]
    fn straight_edge_tangent_is_its_direction() {
        let e = Edge {
            index: 0,
            start: [34.0, 29.5, 20.0],
            mid: [70.0, 29.5, 20.0],
            end: [106.0, 29.5, 20.0],
        };
        let t = edge_tangent(&e, [50.0, 29.5, 20.0], [0.0, 0.0, 1.0]).unwrap();
        assert!(close(t, [1.0, 0.0, 0.0]));
    }

    #[test]
    fn arc_and_circle_tangents_are_square_to_the_radius() {
        let n = [0.0, 0.0, 1.0];
        // Quarter arc of radius 10 about the origin.
        let s = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
        let arc = Edge {
            index: 1,
            start: [10.0, 0.0, 5.0],
            mid: [s, s, 5.0],
            end: [0.0, 10.0, 5.0],
        };
        let t = edge_tangent(&arc, [10.0, 0.0, 5.0], n).unwrap();
        assert!(dot(t, [1.0, 0.0, 0.0]).abs() < 1e-9);
        let circle = Edge {
            index: 2,
            start: [10.0, 0.0, 5.0],
            mid: [-10.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        };
        let t = edge_tangent(&circle, [0.0, 10.0, 5.0], n).unwrap();
        assert!(dot(t, [0.0, 1.0, 0.0]).abs() < 1e-9);
        assert!((len(t) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn edges_are_read() {
        let e = edges(&json!({"edges": [
            {"index": 3, "start": [0, 0, 0], "mid": [1, 0, 0], "end": [2, 0, 0]},
            {"index": 4, "start": [0, 0, 0]}
        ]}));
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].index, 3);
    }

    #[test]
    fn face_x_follows_world_x_or_y() {
        assert!(close(face_x([0.0, 0.0, 1.0]).unwrap(), [1.0, 0.0, 0.0]));
        assert!(close(face_x([1.0, 0.0, 0.0]).unwrap(), [0.0, 1.0, 0.0]));
        assert!(close(face_x([0.0, -1.0, 0.0]).unwrap(), [1.0, 0.0, 0.0]));
    }

    #[test]
    fn thickness_below_the_top_of_a_box() {
        let corners = [[0.0, 0.0, 0.0], [10.0, 10.0, 20.0], [0.0, 10.0, 0.0]];
        assert!(
            (thickness_below(&corners, [5.0, 5.0, 20.0], [0.0, 0.0, 1.0]) - 20.0).abs() < 1e-12
        );
        assert_eq!(thickness_below(&[], [0.0; 3], [0.0, 0.0, 1.0]), 0.0);
    }
}
