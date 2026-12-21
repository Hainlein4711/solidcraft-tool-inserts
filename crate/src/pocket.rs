//! Outline Pocket: cut a closed sketch outline into a body, grown by a clearance, from the
//! body's top (or a picked face), with an optional 45° chamfer round the rim.

use serde_json::{Value, json};

use crate::common::{Call, PlanError, call, field, number, round, round3};
use crate::geom::{Face, V3, dot, parallel, rim_for_body, scale, sub};
use crate::picks::{self, ProfilePick, Target};

/// The least material left under a pocket, mm.
pub const MIN_FLOOR: f64 = 0.4;
/// How far the chamfer cut runs on past the rim, so its end is not on the rim face, mm.
const OVERRUN: f64 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub outline: Vec<ProfilePick>,
    pub target: Target,
    pub clearance: f64,
    pub depth: f64,
    pub rim_chamfer: f64,
}

pub fn request(p: &Value) -> Result<Request, PlanError> {
    let outline = picks::items(p, "outline", 1, 16)?
        .iter()
        .map(|v| picks::profile("outline", v))
        .collect::<Result<Vec<_>, _>>()?;
    let target = picks::items(p, "target", 1, 1)?
        .first()
        .map(|v| picks::target("target", v))
        .ok_or_else(|| field("target", "pick the body or its top face"))??;
    let clearance = number(p, "clearance", 0.5, (0.0, 5.0))?;
    let depth = number(p, "depth", 10.0, (0.5, 300.0))?;
    let rim_chamfer = number(p, "rim_chamfer", 0.0, (0.0, 5.0))?;
    if clearance + rim_chamfer > depth {
        return Err(field(
            "rim_chamfer",
            format!(
                "with the clearance it must not exceed the depth ({} mm)",
                round3(depth)
            ),
        ));
    }
    Ok(Request {
        outline,
        target,
        clearance,
        depth,
        rim_chamfer,
    })
}

/// The picked profiles by sketch, in pick order, each index once.
pub fn groups(outline: &[ProfilePick]) -> Vec<(Value, Vec<u64>)> {
    let mut out: Vec<(Value, Vec<u64>)> = Vec::new();
    for p in outline {
        match out.iter_mut().find(|(s, _)| *s == p.sketch) {
            Some((_, list)) => {
                if !list.contains(&p.index) {
                    list.push(p.index);
                }
            }
            None => out.push((p.sketch.clone(), vec![p.index])),
        }
    }
    out
}

/// The face a pocket goes down from: its index, a point on it and its outward normal.
#[derive(Debug, Clone, PartialEq)]
pub struct Rim {
    pub face: u64,
    pub point: V3,
    pub normal: V3,
}

/// The picked face, or the top of the picked body as [`rim_for_body`] finds it.
pub fn rim(target: &Target, faces: &[Face], sketch_normal: V3) -> Result<Rim, PlanError> {
    let face = match target {
        Target::Face(pick) => faces
            .iter()
            .find(|f| f.index == pick.index)
            .ok_or_else(|| field("target", format!("{} has no face {}", pick.body, pick.index)))?,
        Target::Body(body) => rim_for_body(faces, sketch_normal).ok_or_else(|| {
            field(
                "target",
                format!("{body} has no flat face parallel to the outline's sketch; pick the face to cut into"),
            )
        })?,
    };
    let normal = face
        .normal
        .ok_or_else(|| field("target", "the face to cut into must be flat"))?;
    if !parallel(normal, sketch_normal) {
        return Err(field(
            "target",
            "the face to cut into must be parallel to the outline's sketch",
        ));
    }
    Ok(Rim {
        face: face.index,
        point: face.point,
        normal,
    })
}

/// The extrude direction (as the sketch sees it) that runs into the body from the rim.
fn into(rim: &Rim, sketch_normal: V3) -> &'static str {
    if dot(rim.normal, sketch_normal) > 0.0 {
        "negative"
    } else {
        "positive"
    }
}

fn out_of(rim: &Rim, sketch_normal: V3) -> &'static str {
    if dot(rim.normal, sketch_normal) > 0.0 {
        "positive"
    } else {
        "negative"
    }
}

/// The depth must leave a floor under the pocket.
pub fn check_floor(depth: f64, thickness: f64) -> Result<(), PlanError> {
    if depth > thickness - MIN_FLOOR {
        return Err(field(
            "depth",
            format!(
                "must leave a floor: the body is {} mm thick below the rim, so at most {} mm",
                round3(thickness),
                round3((thickness - MIN_FLOOR).max(0.0))
            ),
        ));
    }
    Ok(())
}

/// The cuts for one sketch's profiles: the outline itself, the clearance band outside it (a thin
/// wall on the outline's outer side), and the tapered chamfer cut that starts `clearance +
/// rim_chamfer` below the rim and widens at 45° to `clearance + rim_chamfer` outside the outline
/// at the rim.
pub fn calls(
    r: &Request,
    body: &str,
    rim: &Rim,
    sketch: &Value,
    profiles: &[u64],
    sketch_normal: V3,
) -> Vec<Call> {
    let from = rim.point.map(round);
    let base = json!({
        "sketch": sketch, "profiles": profiles, "operation": "cut", "targets": [body],
    });
    let with = |extra: Value| {
        let mut p = base.clone();
        if let (Some(p), Some(extra)) = (p.as_object_mut(), extra.as_object()) {
            p.extend(extra.clone());
        }
        p
    };
    let mut out = vec![call(
        "solid.extrude",
        with(json!({
            "from": from, "direction": into(rim, sketch_normal), "distance": round(r.depth),
            "name": "Tool pocket",
        })),
    )];
    if r.clearance > 0.0 {
        out.push(call(
            "solid.extrude",
            with(json!({
                "from": from, "direction": into(rim, sketch_normal), "distance": round(r.depth),
                "thin": true, "side": "outside", "thickness": round(r.clearance),
                "name": "Tool pocket clearance",
            })),
        ));
    }
    if r.rim_chamfer > 0.0 {
        let grow = r.clearance + r.rim_chamfer;
        let start = sub(rim.point, scale(rim.normal, grow)).map(round);
        out.push(call(
            "solid.extrude",
            with(json!({
                "from": start, "direction": out_of(rim, sketch_normal),
                "distance": round(grow + OVERRUN), "taper": 45.0,
                "name": "Tool pocket rim chamfer",
            })),
        ));
    }
    out
}

pub fn reply(r: &Request, body: &str, rim: &Rim, removed: f64) -> Value {
    json!({
        "body": body,
        "rim_face": rim.face,
        "profiles": r.outline.len(),
        "clearance": round3(r.clearance),
        "depth": round3(r.depth),
        "rim_chamfer": round3(r.rim_chamfer),
        "removed_mm3": round3(removed),
        "notes": [
            "The cuts are Extrude features of the outline sketch. If you change the part they cut into, run Outline Pocket again: SolidCraft does not re-run plugin tools."
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::faces;

    fn outline() -> Value {
        json!([{"type": "profile", "sketch": 2, "index": 0}])
    }

    fn base(extra: Value) -> Value {
        let mut p = json!({"outline": outline(), "target": [{"type": "body", "name": "Tray"}]});
        if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
            p.extend(e.clone());
        }
        p
    }

    fn tray_faces() -> Vec<Face> {
        faces(&json!({"faces": [
            {"index": 0, "point": [27, 27, 20], "plane_normal": [0, 0, 1], "surface_type": "plane"},
            {"index": 1, "point": [5, 70, 10], "plane_normal": [0, 1, 0], "surface_type": "plane"},
            {"index": 5, "point": [27, 42, 0], "plane_normal": [0, 0, -1], "surface_type": "plane"},
            {"index": 6, "point": [9, 9, 9], "surface_type": "cylinder"}
        ]}))
    }

    #[test]
    fn defaults() {
        let r = request(&base(json!({}))).unwrap();
        assert_eq!((r.clearance, r.depth, r.rim_chamfer), (0.5, 10.0, 0.0));
        assert_eq!(r.target, Target::Body("Tray".into()));
        assert_eq!(r.outline.len(), 1);
    }

    #[test]
    fn bad_requests_are_refused() {
        for bad in [
            json!({"outline": [], "target": ["Tray"]}),
            json!({"target": ["Tray"]}),
            json!({"outline": outline()}),
            json!({"outline": outline(), "target": ["Tray", "Lid"]}),
            json!({"outline": [{"type": "face", "body": "T", "index": 0, "point": [0, 0, 0]}], "target": ["Tray"]}),
            base(json!({"clearance": -0.1})),
            base(json!({"clearance": 6})),
            base(json!({"depth": 0.1})),
            base(json!({"depth": "deep"})),
            base(json!({"rim_chamfer": 9})),
            base(json!({"depth": 2, "clearance": 1, "rim_chamfer": 1.5})),
        ] {
            assert!(request(&bad).is_err(), "{bad}");
        }
        assert!(request(&base(json!({"depth": 2, "clearance": 1, "rim_chamfer": 1}))).is_ok());
    }

    #[test]
    fn profiles_are_grouped_by_sketch_once_each() {
        let picks: Vec<ProfilePick> = [(2, 0), (3, 1), (2, 1), (2, 0)]
            .iter()
            .map(|&(s, i)| ProfilePick {
                sketch: json!(s),
                index: i,
            })
            .collect();
        assert_eq!(
            groups(&picks),
            vec![(json!(2), vec![0, 1]), (json!(3), vec![1])]
        );
    }

    #[test]
    fn the_rim_of_a_picked_body_is_its_top() {
        let rim = rim(&Target::Body("Tray".into()), &tray_faces(), [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(rim.face, 0);
        assert_eq!(rim.normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_picked_face_must_be_flat_and_parallel() {
        let pick = |index| {
            Target::Face(picks::Pick {
                body: "Tray".into(),
                index,
                point: [0.0; 3],
            })
        };
        assert_eq!(
            rim(&pick(5), &tray_faces(), [0.0, 0.0, 1.0]).map(|r| r.face),
            Ok(5)
        );
        assert!(rim(&pick(1), &tray_faces(), [0.0, 0.0, 1.0]).is_err());
        assert!(rim(&pick(6), &tray_faces(), [0.0, 0.0, 1.0]).is_err());
        assert!(rim(&pick(9), &tray_faces(), [0.0, 0.0, 1.0]).is_err());
        assert!(rim(&Target::Body("Tray".into()), &tray_faces(), [1.0, 0.0, 0.0]).is_err());
    }

    #[test]
    fn floor_check() {
        assert!(check_floor(10.0, 20.0).is_ok());
        assert!(check_floor(19.6, 20.0).is_ok());
        assert!(check_floor(19.7, 20.0).is_err());
        assert!(check_floor(1.0, 0.0).is_err());
    }

    #[test]
    fn cuts_run_into_the_body_whichever_way_the_sketch_faces() {
        let r = request(&base(json!({"rim_chamfer": 1}))).unwrap();
        let top = Rim {
            face: 0,
            point: [27.0, 27.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        };
        let c = calls(&r, "Tray", &top, &json!(2), &[0], [0.0, 0.0, 1.0]);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].params["direction"], json!("negative"));
        assert_eq!(c[0].params["from"], json!([27.0, 27.0, 20.0]));
        assert_eq!(c[0].params["distance"], json!(10.0));
        assert_eq!(c[0].params["targets"], json!(["Tray"]));
        assert_eq!(c[1].params["thin"], json!(true));
        assert_eq!(c[1].params["side"], json!("outside"));
        assert_eq!(c[1].params["thickness"], json!(0.5));
        // The chamfer starts 1.5 mm under the rim and runs 2.5 mm outwards at 45°.
        assert_eq!(c[2].params["from"], json!([27.0, 27.0, 18.5]));
        assert_eq!(c[2].params["direction"], json!("positive"));
        assert_eq!(c[2].params["distance"], json!(2.5));
        assert_eq!(c[2].params["taper"], json!(45.0));
        let flipped = calls(&r, "Tray", &top, &json!(2), &[0], [0.0, 0.0, -1.0]);
        assert_eq!(flipped[0].params["direction"], json!("positive"));
        assert_eq!(flipped[2].params["direction"], json!("negative"));
    }

    #[test]
    fn no_clearance_and_no_chamfer_is_one_cut() {
        let r = request(&base(json!({"clearance": 0}))).unwrap();
        let top = Rim {
            face: 0,
            point: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        };
        assert_eq!(
            calls(&r, "Tray", &top, &json!(2), &[0], [0.0, 0.0, 1.0]).len(),
            1
        );
    }

    #[test]
    fn reply_reports_the_cut() {
        let r = request(&base(json!({}))).unwrap();
        let top = Rim {
            face: 0,
            point: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        };
        let out = reply(&r, "Tray", &top, 13985.0004);
        assert_eq!(out["removed_mm3"], json!(13985.0));
        assert_eq!(out["rim_face"], json!(0));
    }
}
