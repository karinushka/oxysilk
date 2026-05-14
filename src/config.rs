use evdev::KeyCode;
use serde::Deserialize;
use std::collections::HashMap;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Key(KeyCode),
    Layer(u8),
}

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    #[serde(deserialize_with = "deserialize_layers")]
    pub layers: HashMap<u8, HashMap<String, String>>,
}

fn deserialize_layers<'de, D>(
    deserializer: D,
) -> Result<HashMap<u8, HashMap<String, String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let map = HashMap::<String, HashMap<String, String>>::deserialize(deserializer)?;
    let mut result = HashMap::new();
    for (k, v) in map {
        let key = k.parse::<u8>().map_err(serde::de::Error::custom)?;
        result.insert(key, v);
    }
    Ok(result)
}

impl Config {
    pub fn load<P: AsRef<std::path::Path>>(path: P) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn get_key_from_str(s: &str) -> Option<KeyCode> {
        // evdev::KeyCode implements FromStr for its variant names (e.g., "KEY_A").
        KeyCode::from_str(s).ok()
    }

    pub fn resolve_mappings(&self) -> HashMap<u8, HashMap<KeyCode, Action>> {
        let mut resolved_layers = HashMap::new();
        for (layer_id, layer_mappings) in &self.layers {
            let mut resolved_mappings = HashMap::new();
            for (k, v) in layer_mappings {
                if let Some(key) = Self::get_key_from_str(k) {
                    let action = if v.starts_with("LAYER_") {
                        v.strip_prefix("LAYER_")
                            .and_then(|s| s.parse::<u8>().ok())
                            .map(Action::Layer)
                    } else {
                        Self::get_key_from_str(v).map(Action::Key)
                    };

                    if let Some(action) = action {
                        resolved_mappings.insert(key, action);
                    }
                }
            }
            resolved_layers.insert(*layer_id, resolved_mappings);
        }
        resolved_layers
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut layer0 = HashMap::new();
        layer0.insert("KEY_CAPSLOCK".to_string(), "KEY_ESC".to_string());

        let mut layers = HashMap::new();
        layers.insert(0, layer0);

        Config { layers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toml_parsing() {
        let toml_str = r#"
            [layers.0]
            KEY_CAPSLOCK = "KEY_ESC"
            KEY_RIGHTALT = "KEY_LEFTCTRL"

            [layers.1]
            KEY_A = "KEY_B"
        "#;
        let config: Config = toml::from_str(toml_str).expect("Failed to parse TOML");
        assert_eq!(
            config.layers.get(&0).unwrap().get("KEY_CAPSLOCK").unwrap(),
            "KEY_ESC"
        );
        assert_eq!(
            config.layers.get(&1).unwrap().get("KEY_A").unwrap(),
            "KEY_B"
        );
    }

    #[test]
    fn test_layered_parsing() {
        let toml_str = r#"
            [layers.0]
            KEY_SPACE = "LAYER_1"
            KEY_CAPSLOCK = "KEY_ESC"

            [layers.1]
            KEY_A = "KEY_B"
        "#;
        let config: Config = toml::from_str(toml_str).expect("Failed to parse TOML");
        let resolved = config.resolve_mappings();

        assert_eq!(
            resolved.get(&0).unwrap().get(&KeyCode::KEY_SPACE).unwrap(),
            &Action::Layer(1)
        );
        assert_eq!(
            resolved
                .get(&0)
                .unwrap()
                .get(&KeyCode::KEY_CAPSLOCK)
                .unwrap(),
            &Action::Key(KeyCode::KEY_ESC)
        );
        assert_eq!(
            resolved.get(&1).unwrap().get(&KeyCode::KEY_A).unwrap(),
            &Action::Key(KeyCode::KEY_B)
        );
    }

    #[test]
    fn test_key_conversion() {
        let key = Config::get_key_from_str("KEY_ESC");
        assert!(key.is_some());
        assert_eq!(key.unwrap(), KeyCode::KEY_ESC);
    }
}
