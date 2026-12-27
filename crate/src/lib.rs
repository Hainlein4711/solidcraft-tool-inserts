#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod common;
mod geom;
mod host;
mod insert_block;
mod label;
mod names;
mod notch;
mod picks;
mod pocket;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, Call, PlanError};
    use crate::geom;
    use crate::host::commands;
    use crate::insert_block;
    use crate::label;
    use crate::notch;
    use crate::pocket;

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            commands::start();
            run_entry(&entry, &params).map_err(|e| commands::name_field(&entry, e))
        }
    }

    fn run_entry(entry: &str, params: &str) -> Result<String, PluginError> {
        let params: Value =
            serde_json::from_str(params).map_err(|e| invalid("params", e.to_string()))?;
        match entry {
            "insert-block" => {
                let result = run_insert_block(&params);
                if result.is_ok() {
                    let _ = commands::run("view.fit", "{}");
                }
                result
            }
            "outline-pocket" => run_outline_pocket(&params),
            "finger-notch" => run_finger_notch(&params),
            "label-recess" => run_label_recess(&params),
            other => Err(invalid("entry", format!("unknown entry: {other}"))),
        }
    }

    /// Runs the calls in order and returns their replies; `sketches` holds the ids of the
    /// sketches made so far, which [`common::sketch_ref`] placeholders refer to.
    fn run_calls(calls: &[Call], sketches: &mut Vec<Value>) -> Result<Vec<Value>, PluginError> {
        let mut replies = Vec::with_capacity(calls.len());
        for c in calls {
            let mut params = c.params.clone();
            common::resolve_sketch_refs(&mut params, sketches).map_err(from_plan)?;
            let reply = run(c.command, &params)?;
            if c.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&reply)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            replies.push(reply);
        }
        Ok(replies)
    }

    fn run(command: &str, params: &Value) -> Result<Value, PluginError> {
        parse(&commands::run(command, &params.to_string())?)
    }

    fn measure() -> Result<Value, PluginError> {
        run("inspect.measure", &json!({}))
    }

    fn volume(measure: &Value, body: &str, key: &'static str) -> Result<f64, PluginError> {
        common::body_volume(measure, body)
            .ok_or_else(|| invalid(key, format!("there is no body named {body}")))
    }

    fn run_insert_block(params: &Value) -> Result<String, PluginError> {
        let r = insert_block::request(params).map_err(from_plan)?;
        let x0 = common::origin_x(&measure()?);
        let replies = run_calls(&insert_block::calls(&r, x0), &mut Vec::new())?;
        let body = replies
            .last()
            .and_then(|v| v.get("created_bodies")?.get(0)?.as_str())
            .unwrap_or(insert_block::BODY);
        Ok(insert_block::reply(&r, body).to_string())
    }

    fn run_outline_pocket(params: &Value) -> Result<String, PluginError> {
        let r = pocket::request(params).map_err(from_plan)?;
        let body = r.target.body().to_string();
        let before = measure()?;
        let start = volume(&before, &body, "target")?;
        let faces = geom::faces(&run("model.faces", &json!({ "body": body }))?);
        let groups = pocket::groups(&r.outline);
        let mut planned = Vec::with_capacity(groups.len());
        let mut rim: Option<pocket::Rim> = None;
        for (sketch, profiles) in &groups {
            let inspect = run("sketch.inspect", &json!({ "sketch": sketch }))?;
            let (_, normal) = geom::sketch_plane(&inspect)
                .ok_or_else(|| invalid("outline", format!("sketch {sketch} has no plane")))?;
            let known = geom::profile_indices(&inspect);
            if let Some(missing) = profiles.iter().find(|i| !known.contains(i)) {
                return Err(invalid(
                    "outline",
                    format!("sketch {sketch} has no profile {missing}; pick a closed region of it"),
                ));
            }
            let this = pocket::rim(&r.target, &faces, normal).map_err(from_plan)?;
            let rim = rim.get_or_insert(this);
            if !geom::parallel(rim.normal, normal) {
                return Err(invalid(
                    "outline",
                    "all outlines must lie in parallel sketches",
                ));
            }
            planned.push((sketch.clone(), profiles.clone(), normal));
        }
        let rim = rim.ok_or_else(|| invalid("outline", "pick at least one"))?;
        let corners = common::body_corners(&before, &body)
            .ok_or_else(|| invalid("target", format!("{body} cannot be measured")))?;
        pocket::check_floor(
            r.depth,
            geom::thickness_below(&corners, rim.point, rim.normal),
        )
        .map_err(from_plan)?;
        let mut sketches = Vec::new();
        for (sketch, profiles, normal) in &planned {
            run_calls(
                &pocket::calls(&r, &body, &rim, sketch, profiles, *normal),
                &mut sketches,
            )?;
        }
        let removed = start - volume(&measure()?, &body, "target")?;
        if removed <= 1e-6 {
            return Err(invalid(
                "outline",
                "nothing was cut: the outline does not lie over the target body",
            ));
        }
        Ok(pocket::reply(&r, &body, &rim, removed).to_string())
    }

    fn run_finger_notch(params: &Value) -> Result<String, PluginError> {
        let r = notch::request(params).map_err(from_plan)?;
        let mut sketches = Vec::new();
        let mut places = Vec::with_capacity(r.rim.len());
        let mut removed = 0.0;
        let mut volume_now = None;
        for (i, pick) in r.rim.iter().enumerate() {
            let before = match volume_now {
                Some(v) => v,
                None => volume(&measure()?, &pick.body, "rim")?,
            };
            let edges = geom::edges(&run("model.edges", &json!({ "body": pick.body }))?);
            let edge = edges
                .iter()
                .find(|e| e.index == pick.index)
                .ok_or_else(|| {
                    invalid("rim", format!("{} has no edge {}", pick.body, pick.index))
                })?;
            let faces = geom::faces(&run("model.faces", &json!({ "body": pick.body }))?);
            let face = notch::rim_face(&faces, edge, r.face.as_ref()).map_err(from_plan)?;
            let at = notch::place(&r, pick, edge, face).map_err(from_plan)?;
            run_calls(
                &notch::calls(&r, &pick.body, &at, i + 1, sketches.len()),
                &mut sketches,
            )?;
            let after = volume(&measure()?, &pick.body, "rim")?;
            if before - after <= 1e-6 {
                return Err(invalid(
                    "rim",
                    format!(
                        "notch {} cut nothing: pick an edge of the pocket's rim",
                        i + 1
                    ),
                ));
            }
            removed += before - after;
            // The next pick may be on another body; measure afresh then.
            volume_now = r
                .rim
                .get(i + 1)
                .filter(|p| p.body == pick.body)
                .map(|_| after);
            places.push(at);
        }
        Ok(notch::reply(&r, &places, removed).to_string())
    }

    fn run_label_recess(params: &Value) -> Result<String, PluginError> {
        let r = label::request(params).map_err(from_plan)?;
        let body = r.face.body.clone();
        let before = measure()?;
        let start = volume(&before, &body, "face")?;
        let faces = geom::faces(&run("model.faces", &json!({ "body": body }))?);
        let face = faces
            .iter()
            .find(|f| f.index == r.face.index)
            .ok_or_else(|| invalid("face", format!("{body} has no face {}", r.face.index)))?;
        let (center, x, y) = label::frame(&r, face).map_err(from_plan)?;
        if let (Some(corners), Some(n)) = (common::body_corners(&before, &body), face.normal) {
            pocket::check_floor(r.depth, geom::thickness_below(&corners, center, n))
                .map_err(from_plan)?;
        }
        run_calls(&label::calls(&r, &body, center, x, y), &mut Vec::new())?;
        let removed = start - volume(&measure()?, &body, "face")?;
        if removed <= 1e-6 {
            return Err(invalid(
                "face",
                "nothing was cut: pick a point on the body's face",
            ));
        }
        Ok(label::reply(&r, center, removed).to_string())
    }

    fn parse(text: &str) -> Result<Value, PluginError> {
        serde_json::from_str(text).map_err(|e| invalid("reply", e.to_string()))
    }

    fn from_plan(e: PlanError) -> PluginError {
        match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    export!(Plugin);
}
