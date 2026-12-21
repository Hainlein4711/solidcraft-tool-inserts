//! Insert Block: a plain block to cut tool pockets into, sized to drop into a 42 mm-grid bin or
//! to a custom size.

use serde_json::{Value, json};

use crate::common::{
    Call, PlanError, call, choice, field, integer, number, round, round3, sketch_ref,
};

/// The grid pitch of Gridfinity-compatible bins, mm.
pub const GRID: f64 = 42.0;
/// What a bin's outside is short of the full grid, mm (0.25 mm each side).
pub const BIN_GAP: f64 = 0.5;
pub const BODY: &str = "Tool insert";

#[derive(Debug, Clone, PartialEq)]
pub enum Sizing {
    Grid {
        units_x: u32,
        units_y: u32,
        wall: f64,
        clearance: f64,
    },
    Custom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub sizing: Sizing,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub corner_radius: f64,
}

/// The insert's side for `units` grid units: the bin's inside less the clearance,
/// `units · 42 − 0.5 − 2 · wall − clearance`.
pub fn grid_inner(units: u32, wall: f64, clearance: f64) -> f64 {
    f64::from(units) * GRID - BIN_GAP - 2.0 * wall - clearance
}

pub fn request(p: &Value) -> Result<Request, PlanError> {
    let sizing = choice(p, "sizing", "grid", &["grid", "custom"])?;
    let height = number(p, "height", 15.0, (2.0, 300.0))?;
    let corner_radius = number(p, "corner_radius", 2.0, (0.0, 50.0))?;
    let (sizing, width, depth) = if sizing == "grid" {
        let units_x = integer(p, "units_x", 2, (1, 12))?;
        let units_y = integer(p, "units_y", 1, (1, 12))?;
        let wall = number(p, "wall", 1.2, (0.4, 5.0))?;
        let clearance = number(p, "clearance", 0.25, (0.0, 3.0))?;
        let width = grid_inner(units_x, wall, clearance);
        let depth = grid_inner(units_y, wall, clearance);
        // The smallest grid insert (1 unit, 5 mm wall, 3 mm clearance) is 28.5 mm a side.
        (
            Sizing::Grid {
                units_x,
                units_y,
                wall,
                clearance,
            },
            width,
            depth,
        )
    } else {
        let width = number(p, "width", 80.0, (10.0, 600.0))?;
        let depth = number(p, "depth", 40.0, (10.0, 600.0))?;
        (Sizing::Custom, width, depth)
    };
    let largest = width.min(depth) / 2.0 - 0.5;
    if corner_radius > largest {
        return Err(field(
            "corner_radius",
            format!(
                "must be at most {} mm for a {} × {} mm insert",
                round3(largest),
                round3(width),
                round3(depth)
            ),
        ));
    }
    Ok(Request {
        sizing,
        width,
        depth,
        height,
        corner_radius,
    })
}

/// The block at `x0` on X, front-left corner at Y 0, standing on Z 0.
pub fn calls(r: &Request, x0: f64) -> Vec<Call> {
    if r.corner_radius <= 0.0 {
        return vec![call(
            "solid.box",
            json!({
                "length": round(r.width), "width": round(r.depth), "height": round(r.height),
                "corner": [round(x0), 0.0, 0.0], "body_name": BODY, "name": "Tool insert block",
            }),
        )];
    }
    vec![
        call(
            "sketch.create",
            json!({"plane": "XY", "name": "Tool insert outline"}),
        ),
        call(
            "sketch.rectangle.rounded",
            json!({
                "p0": [round(x0), 0.0], "p1": [round(x0 + r.width), round(r.depth)],
                "radius": round(r.corner_radius),
            }),
        ),
        call("sketch.finish", json!({})),
        call(
            "solid.extrude",
            json!({
                "sketch": sketch_ref(0), "operation": "new", "distance": round(r.height),
                "body_name": BODY, "name": "Tool insert block",
            }),
        ),
    ]
}

pub fn reply(r: &Request, body: &str) -> Value {
    let mut out = json!({
        "body": body,
        "width": round3(r.width),
        "depth": round3(r.depth),
        "height": round3(r.height),
        "corner_radius": round3(r.corner_radius),
    });
    match r.sizing {
        Sizing::Grid {
            units_x,
            units_y,
            wall,
            clearance,
        } => {
            out["sizing"] = json!("grid");
            out["units"] = json!([units_x, units_y]);
            out["bin_wall"] = json!(round3(wall));
            out["clearance"] = json!(round3(clearance));
        }
        Sizing::Custom => out["sizing"] = json!("custom"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_formula_matches_the_brief() {
        // 2 units, 1.2 mm wall, 0.25 mm clearance: 84 − 0.5 − 2.4 − 0.25.
        assert!((grid_inner(2, 1.2, 0.25) - 80.85).abs() < 1e-12);
        assert!((grid_inner(1, 1.2, 0.25) - 38.85).abs() < 1e-12);
        assert!((grid_inner(3, 0.8, 0.0) - 123.9).abs() < 1e-12);
    }

    #[test]
    fn defaults_are_a_two_by_one_grid_insert() {
        let r = request(&json!({})).unwrap();
        assert!((r.width - 80.85).abs() < 1e-12);
        assert!((r.depth - 38.85).abs() < 1e-12);
        assert_eq!(r.height, 15.0);
        assert_eq!(r.corner_radius, 2.0);
        let out = reply(&r, "Tool insert");
        assert_eq!(out["units"], json!([2, 1]));
        assert_eq!(out["width"], json!(80.85));
    }

    #[test]
    fn custom_size_is_taken_as_given() {
        let r = request(&json!({"sizing": "custom", "width": 120, "depth": 60, "height": 20, "corner_radius": 0})).unwrap();
        assert_eq!(
            (r.width, r.depth, r.height, r.corner_radius),
            (120.0, 60.0, 20.0, 0.0)
        );
        assert_eq!(reply(&r, "B")["sizing"], json!("custom"));
    }

    #[test]
    fn bad_values_are_refused() {
        for bad in [
            json!({"sizing": "metric"}),
            json!({"units_x": 0}),
            json!({"units_x": 1.5}),
            json!({"units_y": 13}),
            json!({"wall": 0.1}),
            json!({"clearance": -1}),
            json!({"height": 1}),
            json!({"sizing": "custom", "width": 5}),
            json!({"sizing": "custom", "depth": "40"}),
            json!({"corner_radius": 30}),
            json!({"units_x": 1, "units_y": 1, "corner_radius": 19}),
        ] {
            assert!(request(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_thickest_wall_still_leaves_a_usable_insert() {
        let e = request(&json!({"units_x": 1, "wall": 5, "clearance": 3, "corner_radius": 0}));
        assert!(e.is_ok());
        assert_eq!(grid_inner(1, 5.0, 3.0), 28.5);
    }

    #[test]
    fn corner_radius_limit_is_half_the_short_side_less_half_a_millimetre() {
        // 1 × 1 unit: 38.85 mm, so at most 18.925 mm.
        assert!(request(&json!({"units_x": 1, "corner_radius": 18.9})).is_ok());
        assert!(request(&json!({"units_x": 1, "corner_radius": 18.95})).is_err());
    }

    #[test]
    fn sharp_corners_make_a_box_round_ones_a_sketch() {
        let sharp = request(&json!({"corner_radius": 0})).unwrap();
        let c = calls(&sharp, 10.0);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].command, "solid.box");
        assert_eq!(c[0].params["corner"], json!([10.0, 0.0, 0.0]));
        let round_corners = request(&json!({})).unwrap();
        let c = calls(&round_corners, 0.0);
        assert_eq!(
            c.iter().map(|c| c.command).collect::<Vec<_>>(),
            [
                "sketch.create",
                "sketch.rectangle.rounded",
                "sketch.finish",
                "solid.extrude"
            ]
        );
        assert_eq!(c[1].params["p1"], json!([80.85, 38.85]));
        assert_eq!(c[3].params["distance"], json!(15.0));
    }
}
