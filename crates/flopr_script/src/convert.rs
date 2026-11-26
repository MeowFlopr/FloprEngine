use flopr_core::ScriptValue;
use rhai::{Array, Dynamic, Map};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn script_value_to_dynamic(v: &ScriptValue) -> Dynamic {
    match v {
        ScriptValue::Float(x) => Dynamic::from(*x),
        ScriptValue::Int(x) => Dynamic::from(*x),
        ScriptValue::Bool(x) => Dynamic::from(*x),
        ScriptValue::String(s) => Dynamic::from(s.clone()),
        ScriptValue::Array(items) => {
            let arr: Array = items.iter().map(script_value_to_dynamic).collect();
            Dynamic::from_array(arr)
        }
        ScriptValue::Map(entries) => {
            let mut map = Map::new();
            for (k, val) in entries {
                map.insert(k.clone().into(), script_value_to_dynamic(val));
            }
            Dynamic::from_map(map)
        }
    }
}

pub(crate) fn dynamic_to_script_value(d: Dynamic) -> ScriptValue {
    if let Ok(v) = d.as_bool() {
        ScriptValue::Bool(v)
    } else if let Ok(v) = d.as_int() {
        ScriptValue::Int(v)
    } else if let Ok(v) = d.as_float() {
        ScriptValue::Float(v)
    } else if d.is_string() {
        match d.into_string() {
            Ok(s) => ScriptValue::String(s),
            Err(_) => ScriptValue::String(String::new()),
        }
    } else if let Some(arr) = d.read_lock::<Array>() {
        ScriptValue::Array(arr.iter().cloned().map(dynamic_to_script_value).collect())
    } else if let Some(map) = d.read_lock::<Map>() {
        let mut out = BTreeMap::new();
        for (k, v) in map.iter() {
            out.insert(k.to_string(), dynamic_to_script_value(v.clone()));
        }
        ScriptValue::Map(out)
    } else {
        ScriptValue::String(String::new())
    }
}

pub(crate) fn dynamic_to_script_map(map: &Map) -> BTreeMap<String, ScriptValue> {
    let mut out = BTreeMap::new();
    for (k, v) in map.iter() {
        out.insert(k.to_string(), dynamic_to_script_value(v.clone()));
    }
    out
}

pub(crate) fn dynamic_to_json(d: Dynamic) -> Value {
    if d.is_unit() {
        Value::Null
    } else if let Ok(b) = d.as_bool() {
        Value::Bool(b)
    } else if let Ok(i) = d.as_int() {
        json!(i)
    } else if let Ok(f) = d.as_float() {
        json!(f)
    } else if let Ok(s) = d.clone().into_string() {
        Value::String(s)
    } else if let Some(arr) = d.read_lock::<Array>() {
        Value::Array(arr.iter().cloned().map(dynamic_to_json).collect())
    } else if let Some(map) = d.read_lock::<Map>() {
        let mut obj = serde_json::Map::new();
        for (k, v) in map.iter() {
            obj.insert(k.to_string(), dynamic_to_json(v.clone()));
        }
        Value::Object(obj)
    } else {
        Value::Null
    }
}

pub(crate) fn json_to_dynamic(v: &Value) -> Dynamic {
    match v {
        Value::Null => Dynamic::UNIT,
        Value::Bool(b) => Dynamic::from(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Dynamic::from(i)
            } else if let Some(f) = n.as_f64() {
                Dynamic::from(f)
            } else {
                Dynamic::UNIT
            }
        }
        Value::String(s) => Dynamic::from(s.clone()),
        Value::Array(arr) => {
            let out: Array = arr.iter().map(json_to_dynamic).collect();
            Dynamic::from_array(out)
        }
        Value::Object(obj) => {
            let mut map = Map::new();
            for (k, val) in obj {
                map.insert(k.clone().into(), json_to_dynamic(val));
            }
            Dynamic::from_map(map)
        }
    }
}

pub(crate) fn ron_value_to_dynamic(v: &ron::Value) -> Dynamic {
    match v {
        ron::Value::Unit => Dynamic::UNIT,
        ron::Value::Bool(b) => Dynamic::from(*b),
        ron::Value::Char(c) => Dynamic::from(c.to_string()),
        ron::Value::String(s) => Dynamic::from(s.clone()),
        ron::Value::Bytes(b) => {
            let arr: Array = b.iter().map(|&x| Dynamic::from(x as i64)).collect();
            Dynamic::from_array(arr)
        }
        ron::Value::Option(opt) => match opt {
            Some(inner) => ron_value_to_dynamic(inner),
            None => Dynamic::UNIT,
        },
        ron::Value::Number(num) => match num {
            ron::Number::I8(n) => Dynamic::from(*n as i64),
            ron::Number::I16(n) => Dynamic::from(*n as i64),
            ron::Number::I32(n) => Dynamic::from(*n as i64),
            ron::Number::I64(n) => Dynamic::from(*n),
            ron::Number::U8(n) => Dynamic::from(*n as i64),
            ron::Number::U16(n) => Dynamic::from(*n as i64),
            ron::Number::U32(n) => Dynamic::from(*n as i64),
            ron::Number::U64(n) => Dynamic::from(*n as i64),
            ron::Number::F32(f) => Dynamic::from(f.get() as f64),
            ron::Number::F64(f) => Dynamic::from(f.get()),
            _ => Dynamic::UNIT,
        },
        ron::Value::Seq(seq) => {
            let out: Array = seq.iter().map(ron_value_to_dynamic).collect();
            Dynamic::from_array(out)
        }
        ron::Value::Map(m) => {
            let mut map = Map::new();
            for (k, val) in m.iter() {
                let key = match k {
                    ron::Value::String(s) => s.clone(),
                    ron::Value::Char(c) => c.to_string(),
                    other => ron::to_string(other).unwrap_or_default(),
                };
                map.insert(key.into(), ron_value_to_dynamic(val));
            }
            Dynamic::from_map(map)
        }
    }
}
