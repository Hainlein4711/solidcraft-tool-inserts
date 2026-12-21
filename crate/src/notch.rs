//! Finger Notch: a round or slot-shaped recess at a picked point of a pocket's rim, so a tool can
//! be lifted out.

use serde_json::{Value, json};

use crate::common::{Call, PlanError, call, choice, field, number, round, round3, sketch_ref};
use crate::geom::{Edge, Face, V3, add, cross, edge_tangent, project, scale, turn};
use crate::picks::{self, Pick};

/// How far above the rim the round notch's cylinder starts, so no face lies on the rim, mm.
const LEAD: f64 = 1.0;
/// How far a face may lie from an edge's ends and still hold it, mm.
const ON_PLANE: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub rim: Vec<Pick>,
    pub face: Option<Pick>,
    pub shape: String,
    pub diameter: f64,
    pub length: f64,
    pub depth: f64,
    pub angle: f64,
}

pub fn request(p: &Value) -> Result<Request, PlanError> {
    let rim = picks::items(p, "rim", 1, 16)?
        .iter()
        .map(|v| picks::edge("rim", v))
        .collect::<Result<Vec<_>, _>>()?;
    let face = picks::items(p, "face", 0, 1)?
        .first()
        .map(|v| picks::face("face", v))
        .transpose()?;
    let shape = choice(p, "shape", "round", &["round", "slot"])?;
    let diameter = number(p, "diameter", 20.0, (5.0, 80.0))?;
    let length = number(p, "length", 35.0, (5.0, 200.0))?;
    let depth = number(p, "depth", 10.0, (0.5, 200.0))?;
    let angle = number(p, "angle", 0.0, (-90.0, 90.0))?;
    if shape == "slot" && length <= diameter {
        return Err(field(
            "length",
            format!("must be longer than the width ({} mm)", round3(diameter)),
        ));
    }
    if let Some(f) = &face
        && rim.iter().any(|e| e.body != f.body)
    {
        return Err(field(
            "face",
            "must be a face of the body the rim edges belong to",
        ));
    }
    Ok(Request {
        rim,
        face,
        shape,
        diameter,
        length,
        depth,
        angle,
    })
}

/// Where one notch goes: on the rim plane at `center`, cut along `-normal`, its long side along
/// `x` (square to the rim edge for `angle` 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub center: V3,
    pub normal: V3,
    pub x: V3,
}

/// The face the notch is cut down from: the picked one, or of the upward-facing flat faces
/// holding the whole edge, the one facing most upwards (a tray's top rather than the pocket wall).
pub fn rim_face<'a>(
    faces: &'a [Face],
    edge: &Edge,
    picked: Option<&Pick>,
) -> Result<&'a Face, PlanError> {
    if let Some(pick) = picked {
        let f = faces
            .iter()
            .find(|f| f.index == pick.index)
            .ok_or_else(|| field("face", format!("{} has no face {}", pick.body, pick.index)))?;
        return if f.normal.is_some() {
            Ok(f)
        } else {
            Err(field("face", "must be flat"))
        };
    }
    faces
        .iter()
        .filter(|f| {
            f.plane_holds(edge.start, ON_PLANE)
                && f.plane_holds(edge.mid, ON_PLANE)
                && f.plane_holds(edge.end, ON_PLANE)
        })
        .filter(|f| f.normal.is_some_and(|n| n[2] > 1e-9))
        .max_by(|a, b| {
            let up = |f: &Face| f.normal.map(|n| n[2]).unwrap_or(f64::MIN);
            up(a).total_cmp(&up(b))
        })
        .ok_or_else(|| {
            field(
                "rim",
                "the edge lies on no upward-facing flat face; pick the face to cut down from as well",
            )
        })
}

pub fn place(r: &Request, pick: &Pick, edge: &Edge, rim: &Face) -> Result<Place, PlanError> {
    let normal = rim.normal.ok_or_else(|| field("face", "must be flat"))?;
    let tangent = edge_tangent(edge, pick.point, normal).ok_or_else(|| {
        field(
            "rim",
            "an edge square to the face cannot place a notch; pick a rim edge",
        )
    })?;
    let across = cross(normal, tangent);
    Ok(Place {
        center: project(pick.point, rim.point, normal),
        normal,
        x: turn(across, normal, r.angle),
    })
}

/// The calls for the `n`-th notch (from 1); `sketches` counts the sketches made before it.
pub fn calls(r: &Request, body: &str, at: &Place, n: usize, sketches: usize) -> Vec<Call> {
    let name = format!("Finger notch {n}");
    if r.shape == "round" {
        return vec![call(
            "solid.cylinder",
            json!({
                "base": add(at.center, scale(at.normal, LEAD)).map(round),
                "axis": scale(at.normal, -1.0).map(round),
                "diameter": round(r.diameter), "height": round(r.depth + LEAD),
                "operation": "cut", "targets": [body], "name": name,
            }),
        )];
    }
    let y = cross(at.normal, at.x);
    vec![
        call(
            "sketch.create",
            json!({
                "plane": {"origin": at.center.map(round), "x_dir": at.x.map(round), "y_dir": y.map(round)},
                "name": format!("{name} outline"),
            }),
        ),
        call(
            "sketch.slot.center_point",
            json!({
                "center": [0.0, 0.0], "end": [round((r.length - r.diameter) / 2.0), 0.0],
                "width": round(r.diameter),
            }),
        ),
        call("sketch.finish", json!({})),
        call(
            "solid.extrude",
            json!({
                "sketch": sketch_ref(sketches), "operation": "cut", "targets": [body],
                "direction": "negative", "distance": round(r.depth), "name": name,
            }),
        ),
    ]
}

pub fn reply(r: &Request, places: &[Place], removed: f64) -> Value {
    json!({
        "notches": places.len(),
        "shape": r.shape,
        "diameter": round3(r.diameter),
        "length": if r.shape == "slot" { json!(round3(r.length)) } else { Value::Null },
        "depth": round3(r.depth),
        "centers": places.iter().map(|p| p.center.map(round3)).collect::<Vec<_>>(),
        "removed_mm3": round3(removed),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::faces;

    fn edge_pick() -> Value {
        json!({"type": "edge", "body": "Tray", "index": 30, "point": [70, 29.5, 20]})
    }

    fn handle_edge() -> Edge {
        Edge {
            index: 30,
            start: [34.0, 29.5, 20.0],
            mid: [70.0, 29.5, 20.0],
            end: [106.0, 29.5, 20.0],
        }
    }

    fn tray_faces() -> Vec<Face> {
        faces(&json!({"faces": [
            {"index": 0, "point": [5, 5, 20], "plane_normal": [0, 0, 1], "surface_type": "plane"},
            {"index": 7, "point": [50, 29.5, 15], "plane_normal": [0, 1, 0], "surface_type": "plane"},
            {"index": 8, "point": [50, 29.5, 10], "plane_normal": [0, 0, 1], "surface_type": "plane"},
            {"index": 9, "point": [1, 1, 1], "surface_type": "cylinder"}
        ]}))
    }

    #[test]
    fn defaults_and_limits() {
        let r = request(&json!({"rim": [edge_pick()]})).unwrap();
        assert_eq!(
            (r.shape.as_str(), r.diameter, r.depth, r.angle),
            ("round", 20.0, 10.0, 0.0)
        );
        assert_eq!(r.face, None);
        for bad in [
            json!({}),
            json!({"rim": []}),
            json!({"rim": [{"type": "face", "body": "Tray", "index": 0, "point": [0, 0, 0]}]}),
            json!({"rim": [edge_pick()], "shape": "square"}),
            json!({"rim": [edge_pick()], "diameter": 2}),
            json!({"rim": [edge_pick()], "depth": 0}),
            json!({"rim": [edge_pick()], "angle": 100}),
            json!({"rim": [edge_pick()], "shape": "slot", "diameter": 20, "length": 20}),
            json!({"rim": [edge_pick()], "face": [{"type": "face", "body": "Lid", "index": 0, "point": [0, 0, 0]}]}),
            json!({"rim": [edge_pick()], "face": [{"type": "edge", "body": "Tray", "index": 0, "point": [0, 0, 0]}]}),
        ] {
            assert!(request(&bad).is_err(), "{bad}");
        }
        assert!(
            request(&json!({"rim": [edge_pick()], "shape": "slot", "diameter": 20, "length": 21}))
                .is_ok()
        );
    }

    #[test]
    fn the_rim_face_is_the_top_not_the_wall() {
        let f = tray_faces();
        assert_eq!(rim_face(&f, &handle_edge(), None).map(|f| f.index), Ok(0));
        let picked = Pick {
            body: "Tray".into(),
            index: 8,
            point: [0.0; 3],
        };
        assert_eq!(
            rim_face(&f, &handle_edge(), Some(&picked)).map(|f| f.index),
            Ok(8)
        );
        let curved = Pick {
            body: "Tray".into(),
            index: 9,
            point: [0.0; 3],
        };
        assert!(rim_face(&f, &handle_edge(), Some(&curved)).is_err());
        let missing = Pick {
            body: "Tray".into(),
            index: 99,
            point: [0.0; 3],
        };
        assert!(rim_face(&f, &handle_edge(), Some(&missing)).is_err());
        let floating = Edge {
            index: 1,
            start: [0.0, 0.0, 33.0],
            mid: [1.0, 0.0, 33.0],
            end: [2.0, 0.0, 33.0],
        };
        assert!(rim_face(&f, &floating, None).is_err());
        // An upright edge of the pocket lies only on walls: refused unless a face is picked.
        let upright = Edge {
            index: 4,
            start: [50.0, 29.5, 10.0],
            mid: [50.0, 29.5, 15.0],
            end: [50.0, 29.5, 20.0],
        };
        assert!(rim_face(&f, &upright, None).is_err());
    }

    #[test]
    fn a_notch_sits_on_the_rim_across_the_edge() {
        let r = request(&json!({"rim": [edge_pick()]})).unwrap();
        let f = tray_faces();
        let at = place(&r, &r.rim[0], &handle_edge(), &f[0]).unwrap();
        assert_eq!(at.center, [70.0, 29.5, 20.0]);
        assert!(crate::geom::parallel(at.x, [0.0, 1.0, 0.0]));
        let c = calls(&r, "Tray", &at, 1, 0);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].params["base"], json!([70.0, 29.5, 21.0]));
        assert_eq!(c[0].params["axis"], json!([0.0, 0.0, -1.0]));
        assert_eq!(c[0].params["height"], json!(11.0));
        assert_eq!(c[0].params["operation"], json!("cut"));
    }

    #[test]
    fn a_turned_slot_is_sketched_on_the_rim() {
        let r = request(&json!({"rim": [edge_pick()], "shape": "slot", "angle": 90, "length": 35}))
            .unwrap();
        let f = tray_faces();
        let at = place(&r, &r.rim[0], &handle_edge(), &f[0]).unwrap();
        // Turned 90° from across, the slot runs along the edge.
        assert!(crate::geom::parallel(at.x, [1.0, 0.0, 0.0]));
        let c = calls(&r, "Tray", &at, 2, 1);
        assert_eq!(
            c.iter().map(|c| c.command).collect::<Vec<_>>(),
            [
                "sketch.create",
                "sketch.slot.center_point",
                "sketch.finish",
                "solid.extrude"
            ]
        );
        assert_eq!(c[1].params["end"], json!([7.5, 0.0]));
        assert_eq!(c[3].params["sketch"], sketch_ref(1));
        assert_eq!(c[3].params["direction"], json!("negative"));
        assert_eq!(c[3].params["name"], json!("Finger notch 2"));
        let plane = &c[0].params["plane"];
        let x = crate::geom::vec3(plane.get("x_dir")).unwrap();
        let y = crate::geom::vec3(plane.get("y_dir")).unwrap();
        // x × y is the rim's outward normal, so "negative" cuts into the body.
        assert_eq!(cross(x, y).map(round), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_pick_off_the_rim_plane_is_brought_onto_it() {
        let r = request(&json!({"rim": [{"type": "edge", "body": "Tray", "index": 30, "point": [70, 29.5, 19.9]}]})).unwrap();
        let f = tray_faces();
        let at = place(&r, &r.rim[0], &handle_edge(), &f[0]).unwrap();
        assert!((at.center[2] - 20.0).abs() < 1e-12);
        let out = reply(&r, &[at], 3141.59265);
        assert_eq!(out["notches"], json!(1));
        assert_eq!(out["length"], Value::Null);
        assert_eq!(out["removed_mm3"], json!(3141.593));
    }

    #[test]
    fn an_edge_square_to_the_face_is_refused() {
        let r = request(&json!({"rim": [edge_pick()]})).unwrap();
        let upright = Edge {
            index: 3,
            start: [0.0, 0.0, 0.0],
            mid: [0.0, 0.0, 10.0],
            end: [0.0, 0.0, 20.0],
        };
        assert!(place(&r, &r.rim[0], &upright, &tray_faces()[0]).is_err());
    }
}
