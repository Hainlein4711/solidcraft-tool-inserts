//! Label Recess: a shallow rectangular recess for a label strip, centred on a picked point of a
//! flat face.

use serde_json::{Value, json};

use crate::common::{Call, PlanError, call, field, number, round, round3, sketch_ref};
use crate::geom::{Face, V3, cross, face_x, project, turn};
use crate::picks::{self, Pick};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub face: Pick,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub corner_radius: f64,
    pub angle: f64,
}

pub fn request(p: &Value) -> Result<Request, PlanError> {
    let face = picks::items(p, "face", 1, 1)?
        .first()
        .map(|v| picks::face("face", v))
        .ok_or_else(|| field("face", "pick the face where the label goes"))??;
    let width = number(p, "width", 40.0, (5.0, 300.0))?;
    let height = number(p, "height", 12.0, (3.0, 100.0))?;
    let depth = number(p, "depth", 0.6, (0.2, 10.0))?;
    let corner_radius = number(p, "corner_radius", 1.0, (0.0, 50.0))?;
    let angle = number(p, "angle", 0.0, (-180.0, 180.0))?;
    if corner_radius > 0.0 && corner_radius >= width.min(height) / 2.0 {
        return Err(field(
            "corner_radius",
            format!(
                "must be less than half the label's shorter side ({} mm)",
                round3(width.min(height) / 2.0)
            ),
        ));
    }
    Ok(Request {
        face,
        width,
        height,
        depth,
        corner_radius,
        angle,
    })
}

/// The recess's frame: centre on the face, x along world X laid onto it (or Y), turned by `angle`.
pub fn frame(r: &Request, face: &Face) -> Result<(V3, V3, V3), PlanError> {
    let n = face.normal.ok_or_else(|| field("face", "must be flat"))?;
    let x = face_x(n).ok_or_else(|| field("face", "must be flat"))?;
    let x = turn(x, n, r.angle);
    Ok((project(r.face.point, face.point, n), x, cross(n, x)))
}

pub fn calls(r: &Request, body: &str, center: V3, x: V3, y: V3) -> Vec<Call> {
    let (hw, hh) = (r.width / 2.0, r.height / 2.0);
    let rectangle = if r.corner_radius > 0.0 {
        call(
            "sketch.rectangle.rounded",
            json!({"p0": [round(-hw), round(-hh)], "p1": [round(hw), round(hh)], "radius": round(r.corner_radius)}),
        )
    } else {
        call(
            "sketch.rectangle.two_point",
            json!({"p0": [round(-hw), round(-hh)], "p1": [round(hw), round(hh)]}),
        )
    };
    vec![
        call(
            "sketch.create",
            json!({
                "plane": {"origin": center.map(round), "x_dir": x.map(round), "y_dir": y.map(round)},
                "name": "Label recess outline",
            }),
        ),
        rectangle,
        call("sketch.finish", json!({})),
        call(
            "solid.extrude",
            json!({
                "sketch": sketch_ref(0), "operation": "cut", "targets": [body],
                "direction": "negative", "distance": round(r.depth), "name": "Label recess",
            }),
        ),
    ]
}

pub fn reply(r: &Request, center: V3, removed: f64) -> Value {
    json!({
        "body": r.face.body,
        "width": round3(r.width),
        "height": round3(r.height),
        "depth": round3(r.depth),
        "center": center.map(round3),
        "removed_mm3": round3(removed),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::faces;

    fn face_pick() -> Value {
        json!([{"type": "face", "body": "Tray", "index": 0, "point": [75, 10, 20]}])
    }

    #[test]
    fn defaults_and_limits() {
        let r = request(&json!({"face": face_pick()})).unwrap();
        assert_eq!(
            (r.width, r.height, r.depth, r.corner_radius),
            (40.0, 12.0, 0.6, 1.0)
        );
        for bad in [
            json!({}),
            json!({"face": []}),
            json!({"face": [{"type": "edge", "body": "Tray", "index": 0, "point": [0, 0, 0]}]}),
            json!({"face": face_pick(), "width": 1}),
            json!({"face": face_pick(), "depth": 11}),
            json!({"face": face_pick(), "corner_radius": 6}),
            json!({"face": face_pick(), "height": 10, "corner_radius": 5}),
            json!({"face": face_pick(), "angle": 270}),
        ] {
            assert!(request(&bad).is_err(), "{bad}");
        }
        assert!(request(&json!({"face": face_pick(), "corner_radius": 0})).is_ok());
    }

    #[test]
    fn the_recess_is_sketched_on_the_face_and_cut_inwards() {
        let r = request(&json!({"face": face_pick()})).unwrap();
        let top = faces(&json!({"faces": [
            {"index": 0, "point": [5, 5, 20], "plane_normal": [0, 0, 1], "surface_type": "plane"}
        ]}));
        let (c, x, y) = frame(&r, &top[0]).unwrap();
        assert_eq!(c, [75.0, 10.0, 20.0]);
        assert_eq!(x, [1.0, 0.0, 0.0]);
        assert_eq!(y, [0.0, 1.0, 0.0]);
        let calls = calls(&r, "Tray", c, x, y);
        assert_eq!(calls[1].command, "sketch.rectangle.rounded");
        assert_eq!(calls[1].params["p1"], json!([20.0, 6.0]));
        assert_eq!(calls[3].params["direction"], json!("negative"));
        assert_eq!(calls[3].params["distance"], json!(0.6));
        let sharp = request(&json!({"face": face_pick(), "corner_radius": 0})).unwrap();
        assert_eq!(
            super::calls(&sharp, "Tray", c, x, y)[1].command,
            "sketch.rectangle.two_point"
        );
        assert_eq!(reply(&r, c, 288.0)["removed_mm3"], json!(288.0));
    }

    #[test]
    fn a_curved_face_is_refused() {
        let r = request(&json!({"face": face_pick()})).unwrap();
        let round_face = faces(
            &json!({"faces": [{"index": 0, "point": [5, 5, 20], "surface_type": "cylinder"}]}),
        );
        assert!(frame(&r, &round_face[0]).is_err());
    }
}
