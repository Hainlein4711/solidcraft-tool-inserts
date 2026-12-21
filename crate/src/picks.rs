//! Reading the selection references SolidCraft sends for picked profiles, faces, edges and bodies.

use serde_json::Value;

use crate::common::{PlanError, field};
use crate::geom::{V3, vec3};

/// A sketch region: the sketch's id (or name) and the profile's index in it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfilePick {
    pub sketch: Value,
    pub index: u64,
}

/// A picked face or edge: its body, its index there and the point clicked.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub body: String,
    pub index: u64,
    pub point: V3,
}

/// What a pocket is cut into: a body (its top is found) or one face of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Body(String),
    Face(Pick),
}

impl Target {
    pub fn body(&self) -> &str {
        match self {
            Target::Body(b) => b,
            Target::Face(p) => &p.body,
        }
    }
}

/// The items of a selection field: required, a list, `min..=max` long.
pub fn items<'a>(
    params: &'a Value,
    key: &'static str,
    min: usize,
    max: usize,
) -> Result<&'a [Value], PlanError> {
    let list = match params.get(key) {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a.as_slice(),
        Some(_) => return Err(field(key, "must be a list of picks")),
    };
    if list.len() < min {
        return Err(field(
            key,
            if min == 1 {
                "pick at least one".to_string()
            } else {
                format!("pick at least {min}")
            },
        ));
    }
    if list.len() > max {
        return Err(field(key, format!("pick at most {max}")));
    }
    Ok(list)
}

fn kind(v: &Value) -> Option<&str> {
    v.get("type").and_then(Value::as_str)
}

pub fn profile(key: &'static str, v: &Value) -> Result<ProfilePick, PlanError> {
    if kind(v) != Some("profile") {
        return Err(field(
            key,
            "pick sketch profiles (closed regions of a sketch)",
        ));
    }
    let sketch = match v.get("sketch") {
        Some(s @ Value::Number(n)) if n.as_u64().is_some() => s.clone(),
        Some(Value::String(s)) if !s.trim().is_empty() => Value::String(s.clone()),
        _ => return Err(field(key, "a profile pick names no sketch")),
    };
    let index = v
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field(key, "a profile pick has no index"))?;
    Ok(ProfilePick { sketch, index })
}

fn located(key: &'static str, v: &Value, what: &str) -> Result<Pick, PlanError> {
    if kind(v) != Some(what) {
        return Err(field(key, format!("pick {what}s")));
    }
    let body = v
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.trim().is_empty())
        .ok_or_else(|| field(key, format!("a {what} pick names no body")))?;
    let index = v
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field(key, format!("a {what} pick has no index")))?;
    let point = vec3(v.get("point"))
        .ok_or_else(|| field(key, format!("a {what} pick has no point [x, y, z]")))?;
    Ok(Pick {
        body: body.to_string(),
        index,
        point,
    })
}

pub fn face(key: &'static str, v: &Value) -> Result<Pick, PlanError> {
    located(key, v, "face")
}

pub fn edge(key: &'static str, v: &Value) -> Result<Pick, PlanError> {
    located(key, v, "edge")
}

/// A body pick, `{"type": "body", "name": …}`, or a face pick; a plain name is a body too.
pub fn target(key: &'static str, v: &Value) -> Result<Target, PlanError> {
    match (v, kind(v)) {
        (Value::String(s), _) if !s.trim().is_empty() => Ok(Target::Body(s.clone())),
        (_, Some("body")) => v
            .get("name")
            .or_else(|| v.get("body"))
            .and_then(Value::as_str)
            .filter(|b| !b.trim().is_empty())
            .map(|b| Target::Body(b.to_string()))
            .ok_or_else(|| field(key, "a body pick names no body")),
        (_, Some("face")) => face(key, v).map(Target::Face),
        _ => Err(field(key, "pick the body or its top face")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn item_counts_are_checked() {
        let p = json!({"a": [1, 2, 3], "b": 5, "c": []});
        assert_eq!(items(&p, "a", 1, 3).map(<[Value]>::len), Ok(3));
        assert!(items(&p, "a", 1, 2).is_err());
        assert!(items(&p, "b", 1, 2).is_err());
        assert!(items(&p, "c", 1, 2).is_err());
        assert_eq!(items(&p, "c", 0, 2).map(<[Value]>::len), Ok(0));
        assert!(items(&p, "missing", 1, 2).is_err());
        assert_eq!(items(&p, "missing", 0, 2).map(<[Value]>::len), Ok(0));
    }

    #[test]
    fn profiles_are_read() {
        let p = profile(
            "outline",
            &json!({"type": "profile", "sketch": 2, "index": 0}),
        )
        .unwrap();
        assert_eq!(
            p,
            ProfilePick {
                sketch: json!(2),
                index: 0
            }
        );
        let named = profile(
            "outline",
            &json!({"type": "profile", "sketch": "Wrench", "index": 1}),
        );
        assert_eq!(named.map(|p| p.sketch), Ok(json!("Wrench")));
        assert!(profile("outline", &json!({"type": "face", "body": "A", "index": 0})).is_err());
        assert!(profile("outline", &json!({"type": "profile", "index": 0})).is_err());
        assert!(
            profile(
                "outline",
                &json!({"type": "profile", "sketch": -1, "index": 0})
            )
            .is_err()
        );
        assert!(profile("outline", &json!({"type": "profile", "sketch": 2})).is_err());
        assert!(profile("outline", &json!("x")).is_err());
    }

    #[test]
    fn faces_and_edges_need_body_index_and_point() {
        let f = json!({"type": "face", "body": "Tray", "index": 0, "point": [1, 2, 3]});
        assert_eq!(
            face("face", &f),
            Ok(Pick {
                body: "Tray".into(),
                index: 0,
                point: [1.0, 2.0, 3.0]
            })
        );
        assert!(edge("rim", &f).is_err());
        assert!(face("face", &json!({"type": "face", "body": "Tray", "index": 0})).is_err());
        assert!(
            face(
                "face",
                &json!({"type": "face", "index": 0, "point": [1, 2, 3]})
            )
            .is_err()
        );
        assert!(
            face(
                "face",
                &json!({"type": "face", "body": "T", "point": [1, 2, 3]})
            )
            .is_err()
        );
        let e = json!({"type": "edge", "body": "Tray", "index": 7, "point": [1, 2, 3]});
        assert_eq!(edge("rim", &e).map(|p| p.index), Ok(7));
    }

    #[test]
    fn targets_are_bodies_or_faces() {
        assert_eq!(
            target("target", &json!("Tray")),
            Ok(Target::Body("Tray".into()))
        );
        assert_eq!(
            target("target", &json!({"type": "body", "name": "Tray"})),
            Ok(Target::Body("Tray".into()))
        );
        let f = target(
            "target",
            &json!({"type": "face", "body": "Tray", "index": 0, "point": [0, 0, 20]}),
        );
        assert_eq!(f.map(|t| t.body().to_string()), Ok("Tray".to_string()));
        assert!(
            target(
                "target",
                &json!({"type": "edge", "body": "T", "index": 0, "point": [0, 0, 0]})
            )
            .is_err()
        );
        assert!(target("target", &json!({"type": "body"})).is_err());
        assert!(target("target", &json!("  ")).is_err());
    }
}
