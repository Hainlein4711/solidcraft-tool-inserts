use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

pub fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field {
        field,
        reason: reason.into(),
    }
}

/// Rounds to 1e-9 mm, so the numbers sent to the host carry no float noise, and drops `-0`.
pub fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

/// Rounds a reported value to three decimals (µm / mm³), dropping `-0`.
pub fn round3(v: f64) -> f64 {
    let r = (v * 1e3).round() / 1e3;
    if r == 0.0 { 0.0 } else { r }
}

pub fn number(
    params: &Value,
    key: &'static str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(n)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

/// A whole number within `range`; `2.0` is taken, `2.5` is refused.
pub fn integer(
    params: &Value,
    key: &'static str,
    default: u32,
    range: (u32, u32),
) -> Result<u32, PlanError> {
    let n = number(
        params,
        key,
        f64::from(default),
        (f64::from(range.0), f64::from(range.1)),
    )?;
    if n.fract() != 0.0 {
        return Err(field(key, "must be a whole number"));
    }
    // In range and whole, so the conversion is exact.
    Ok(n as u32)
}

pub fn choice(
    params: &Value,
    key: &'static str,
    default: &str,
    allowed: &[&str],
) -> Result<String, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| field(key, "must be a string"))?;
            if allowed.contains(&s) {
                Ok(s.to_string())
            } else {
                Err(field(
                    key,
                    format!("must be one of: {}", allowed.join(", ")),
                ))
            }
        }
    }
}

/// The largest X any body reaches in an `inspect.measure` reply.
pub fn max_x(measure: &Value) -> Option<f64> {
    measure
        .get("bodies")?
        .as_array()?
        .iter()
        .filter_map(|b| b.get("bbox")?.get("max")?.get(0)?.as_f64())
        .reduce(f64::max)
}

/// Where a new part starts on X: 10 mm right of everything there is, or at 0 in an empty design.
pub fn origin_x(measure: &Value) -> f64 {
    round(max_x(measure).map(|x| x + 10.0).unwrap_or(0.0))
}

/// The volume of one body in an `inspect.measure` reply.
pub fn body_volume(measure: &Value, body: &str) -> Option<f64> {
    measure
        .get("bodies")?
        .as_array()?
        .iter()
        .find(|b| b.get("name").and_then(Value::as_str) == Some(body))?
        .get("volume_mm3")?
        .as_f64()
}

/// The 8 corners of one body's bounding box in an `inspect.measure` reply.
pub fn body_corners(measure: &Value, body: &str) -> Option<Vec<[f64; 3]>> {
    let b = measure
        .get("bodies")?
        .as_array()?
        .iter()
        .find(|b| b.get("name").and_then(Value::as_str) == Some(body))?
        .get("bbox")?;
    let lo = crate::geom::vec3(b.get("min"))?;
    let hi = crate::geom::vec3(b.get("max"))?;
    let mut out = Vec::with_capacity(8);
    for &x in &[lo[0], hi[0]] {
        for &y in &[lo[1], hi[1]] {
            for &z in &[lo[2], hi[2]] {
                out.push([x, y, z]);
            }
        }
    }
    Some(out)
}

/// One host command call of a plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub command: &'static str,
    pub params: Value,
}

pub fn call(command: &'static str, params: Value) -> Call {
    Call { command, params }
}

/// The command whose reply gives the id later calls refer to with [`sketch_ref`].
pub const SKETCH_CREATE: &str = "sketch.create";

const SKETCH_REF: &str = "$sketch";

/// A placeholder for the id of the `index`-th sketch a plan creates (counted from 0).
pub fn sketch_ref(index: usize) -> Value {
    json!({ SKETCH_REF: index })
}

/// The sketch id in a `sketch.create` reply.
pub fn sketch_id(reply: &Value) -> Option<Value> {
    match reply.get("sketch")? {
        id @ (Value::Number(_) | Value::String(_)) => Some(id.clone()),
        _ => None,
    }
}

/// Replaces every [`sketch_ref`] placeholder in `params` with the id of that sketch.
pub fn resolve_sketch_refs(params: &mut Value, sketches: &[Value]) -> Result<(), PlanError> {
    let wanted = params
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get(SKETCH_REF))
        .map(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));
    match wanted {
        Some(index) => {
            let id = index
                .and_then(|i| sketches.get(i))
                .ok_or_else(|| field("sketch", "refers to a sketch this entry has not made"))?;
            *params = id.clone();
            Ok(())
        }
        None => match params {
            Value::Array(items) => items
                .iter_mut()
                .try_for_each(|v| resolve_sketch_refs(v, sketches)),
            Value::Object(map) => map
                .values_mut()
                .try_for_each(|v| resolve_sketch_refs(v, sketches)),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_default_accept_range_and_refuse_the_rest() {
        let p = json!({"a": 2.5, "b": "x", "c": -1.0, "d": f64::MAX});
        assert_eq!(number(&p, "a", 1.0, (0.0, 3.0)), Ok(2.5));
        assert_eq!(number(&p, "missing", 1.0, (0.0, 3.0)), Ok(1.0));
        assert_eq!(number(&json!({"a": null}), "a", 1.0, (0.0, 3.0)), Ok(1.0));
        assert!(number(&p, "b", 1.0, (0.0, 3.0)).is_err());
        assert!(number(&p, "c", 1.0, (0.0, 3.0)).is_err());
        assert!(number(&p, "d", 1.0, (0.0, 3.0)).is_err());
        assert_eq!(number(&json!({"a": 3.0}), "a", 1.0, (0.0, 3.0)), Ok(3.0));
    }

    #[test]
    fn integers_must_be_whole() {
        assert_eq!(integer(&json!({"n": 3}), "n", 1, (1, 10)), Ok(3));
        assert_eq!(integer(&json!({"n": 3.0}), "n", 1, (1, 10)), Ok(3));
        assert_eq!(integer(&json!({}), "n", 2, (1, 10)), Ok(2));
        assert!(integer(&json!({"n": 2.5}), "n", 1, (1, 10)).is_err());
        assert!(integer(&json!({"n": 0}), "n", 1, (1, 10)).is_err());
        assert!(integer(&json!({"n": 11}), "n", 1, (1, 10)).is_err());
        assert!(integer(&json!({"n": "3"}), "n", 1, (1, 10)).is_err());
    }

    #[test]
    fn choices_are_checked() {
        let allowed = ["round", "slot"];
        assert_eq!(
            choice(&json!({}), "s", "round", &allowed).as_deref(),
            Ok("round")
        );
        assert_eq!(
            choice(&json!({"s": "slot"}), "s", "round", &allowed).as_deref(),
            Ok("slot")
        );
        assert!(choice(&json!({"s": "square"}), "s", "round", &allowed).is_err());
        assert!(choice(&json!({"s": 1}), "s", "round", &allowed).is_err());
    }

    #[test]
    fn origin_is_right_of_existing_bodies() {
        assert_eq!(origin_x(&json!({"bodies": []})), 0.0);
        let m = json!({"bodies": [
            {"name": "A", "volume_mm3": 10.0, "bbox": {"min": [0, 0, 0], "max": [40, 5, 5]}},
            {"name": "B", "volume_mm3": 20.0, "bbox": {"min": [0, 0, 0], "max": [90, 5, 8]}}
        ]});
        assert_eq!(origin_x(&m), 100.0);
        assert_eq!(body_volume(&m, "B"), Some(20.0));
        assert_eq!(body_volume(&m, "C"), None);
        let corners = body_corners(&m, "B").unwrap();
        assert_eq!(corners.len(), 8);
        assert!(corners.contains(&[90.0, 5.0, 8.0]));
        assert!(corners.contains(&[0.0, 0.0, 0.0]));
        assert_eq!(body_corners(&json!({}), "B"), None);
    }

    #[test]
    fn rounding_drops_noise_and_negative_zero() {
        assert_eq!(round(0.1 + 0.2), 0.3);
        assert_eq!(round(-0.0), 0.0);
        assert_eq!(round3(1.23456), 1.235);
        assert_eq!(round3(-0.0001), 0.0);
    }

    #[test]
    fn sketch_refs_are_replaced_with_created_ids() {
        let mut params = json!({"sketch": sketch_ref(1), "distance": 5.0});
        resolve_sketch_refs(&mut params, &[json!(4), json!(7)]).unwrap();
        assert_eq!(params, json!({"sketch": 7, "distance": 5.0}));
    }

    #[test]
    fn a_ref_to_a_sketch_not_yet_made_is_an_error() {
        let mut params = json!({"sketch": sketch_ref(2)});
        let err = resolve_sketch_refs(&mut params, &[json!(1)]).unwrap_err();
        assert!(matches!(
            err,
            PlanError::Field {
                field: "sketch",
                ..
            }
        ));
    }

    #[test]
    fn sketch_id_is_read_from_the_reply() {
        assert_eq!(sketch_id(&json!({"sketch": 3})), Some(json!(3)));
        assert_eq!(sketch_id(&json!({"sketch": "S"})), Some(json!("S")));
        assert_eq!(sketch_id(&json!({"name": "S"})), None);
    }
}
