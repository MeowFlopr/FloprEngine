use serde::Deserialize;

pub(crate) fn deserialize_color_flexible<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    match val {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Array(arr) if arr.len() >= 3 => {
            let r = (arr[0].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (arr[1].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = (arr[2].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            if arr.len() >= 4 {
                let a = (arr[3].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                Ok(format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
            } else {
                Ok(format!("#{r:02x}{g:02x}{b:02x}"))
            }
        }
        _ => Ok(String::from("#d9dde6")),
    }
}

pub(crate) fn deserialize_rgb_flexible<'de, D>(deserializer: D) -> Result<[f32; 3], D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct RgbVisitor;

    impl<'de> serde::de::Visitor<'de> for RgbVisitor {
        type Value = [f32; 3];

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an RGB [r, g, b] array or hex string")
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            let c = resolve_color_srgb(v, None);
            Ok([c[0], c[1], c[2]])
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let r = seq.next_element::<f32>()?.unwrap_or(1.0);
            let g = seq.next_element::<f32>()?.unwrap_or(1.0);
            let b = seq.next_element::<f32>()?.unwrap_or(1.0);
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok([r, g, b])
        }
    }

    deserializer.deserialize_any(RgbVisitor)
}

pub(crate) fn deserialize_opt_color_flexible<'de, D>(
    deserializer: D,
) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    match val {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(s) if s.trim().is_empty() => Ok(None),
        serde_json::Value::String(s) => Ok(Some(s)),
        serde_json::Value::Array(arr) if arr.len() >= 3 => {
            let r = (arr[0].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (arr[1].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = (arr[2].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            Ok(Some(format!("#{r:02x}{g:02x}{b:02x}")))
        }
        _ => Ok(None),
    }
}

pub(crate) fn deserialize_keyframes_flexible<'de, D>(
    deserializer: D,
) -> Result<Vec<(f32, [f32; 4])>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct FlexVec4([f32; 4]);

    impl<'de> serde::Deserialize<'de> for FlexVec4 {
        fn deserialize<D2>(deserializer: D2) -> Result<Self, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            struct VecVisitor;

            impl<'de> serde::de::Visitor<'de> for VecVisitor {
                type Value = FlexVec4;

                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a 3- or 4-element float sequence or tuple")
                }

                fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
                where
                    A: serde::de::SeqAccess<'de>,
                {
                    let mut arr = [0.0_f32; 4];
                    let mut idx = 0usize;
                    while let Some(v) = seq.next_element::<f32>()? {
                        if idx < 4 {
                            arr[idx] = v;
                        }
                        idx += 1;
                    }
                    Ok(FlexVec4(arr))
                }
            }

            deserializer.deserialize_any(VecVisitor)
        }
    }

    struct KeyframeItem((f32, [f32; 4]));

    impl<'de> serde::Deserialize<'de> for KeyframeItem {
        fn deserialize<D2>(deserializer: D2) -> Result<Self, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            struct ItemVisitor;

            impl<'de> serde::de::Visitor<'de> for ItemVisitor {
                type Value = KeyframeItem;

                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a keyframe tuple (t, [x, y, z(, w)]) or map { t, value }")
                }

                fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
                where
                    A: serde::de::SeqAccess<'de>,
                {
                    let t: f32 = seq
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
                    let vals: FlexVec4 = seq
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(1, &self))?;
                    Ok(KeyframeItem((t, vals.0)))
                }

                fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
                where
                    M: serde::de::MapAccess<'de>,
                {
                    let mut t: Option<f32> = None;
                    let mut vals: Option<FlexVec4> = None;
                    while let Some(key) = map.next_key::<String>()? {
                        match key.as_str() {
                            "t" | "time" => t = Some(map.next_value()?),
                            "v" | "value" | "values" => vals = Some(map.next_value()?),
                            _ => {
                                let _: serde::de::IgnoredAny = map.next_value()?;
                            }
                        }
                    }
                    let time = t.ok_or_else(|| serde::de::Error::missing_field("t"))?;
                    let v = vals.ok_or_else(|| serde::de::Error::missing_field("value"))?;
                    Ok(KeyframeItem((time, v.0)))
                }
            }

            deserializer.deserialize_any(ItemVisitor)
        }
    }

    let items: Vec<KeyframeItem> = Vec::deserialize(deserializer)?;
    Ok(items.into_iter().map(|i| i.0).collect())
}

pub fn resolve_color_srgb(raw: &str, palette: Option<&str>) -> [f32; 4] {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(255) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(255) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(255) as f32 / 255.0;
            return [r, g, b, 1.0];
        }
        if hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(255) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(255) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(255) as f32 / 255.0;
            let a = u8::from_str_radix(&hex[6..8], 16).unwrap_or(255) as f32 / 255.0;
            return [r, g, b, a];
        }
    }
    let key = t.to_ascii_lowercase();
    let _ = palette;
    match key.as_str() {
        "white" => [1.0, 1.0, 1.0, 1.0],
        "black" => [0.06, 0.06, 0.08, 1.0],
        "red" | "ruby" => [0.85, 0.18, 0.22, 1.0],
        "green" | "jade" => [0.22, 0.78, 0.45, 1.0],
        "blue" | "cobalt" => [0.22, 0.48, 0.92, 1.0],
        "gold" => [0.95, 0.76, 0.24, 1.0],
        "silver" | "steel" => [0.74, 0.78, 0.84, 1.0],
        "iron" => [0.38, 0.40, 0.44, 1.0],
        "bronze" | "copper" => [0.76, 0.46, 0.28, 1.0],
        "wood" | "oak" => [0.54, 0.34, 0.18, 1.0],
        "bark" => [0.34, 0.22, 0.14, 1.0],
        "stone" | "rock" | "gray" | "grey" => [0.48, 0.50, 0.54, 1.0],
        "grass" | "leaf" | "moss" => [0.30, 0.62, 0.24, 1.0],
        "sand" => [0.86, 0.78, 0.56, 1.0],
        "cyan" => [0.24, 0.88, 0.95, 1.0],
        "purple" | "amethyst" => [0.64, 0.32, 0.88, 1.0],
        "orange" => [0.94, 0.48, 0.16, 1.0],
        "cream" => [0.95, 0.91, 0.82, 1.0],
        _ => [0.82, 0.84, 0.88, 1.0],
    }
}
