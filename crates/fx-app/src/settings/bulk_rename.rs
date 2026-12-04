use crate::bulk_rename::{Chain, Order, Step};
use serde::{Deserialize, Deserializer, Serialize};

#[cfg(test)]
mod tests;

/// A named chain saved by the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Preset {
    pub fn new(name: &str, chain: &Chain) -> Self {
        Self {
            name: name.to_owned(),
            steps: chain.steps.clone(),
        }
    }

    pub fn chain(&self) -> Chain {
        Chain {
            steps: self.steps.clone(),
        }
    }
}

/// The bulk rename dialog: saved presets, the chain used last and the dialog layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BulkRenameSettings {
    pub order: Order,
    pub restart_per_folder: bool,
    /// Window size remembered across openings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<[f32; 2]>,
    /// Width of the rule panel, left of the divider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_width: Option<f32>,
    #[serde(deserialize_with = "lenient_chain")]
    pub last: Chain,
    #[serde(deserialize_with = "lenient_presets")]
    pub presets: Vec<Preset>,
}

impl BulkRenameSettings {
    pub fn preset(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.name == name)
    }

    /// Saves `chain` as `name`, replacing a preset of that name.
    pub fn save_preset(&mut self, name: &str, chain: &Chain) {
        let preset = Preset::new(name, chain);
        match self.presets.iter_mut().find(|p| p.name == name) {
            Some(existing) => *existing = preset,
            None => self.presets.push(preset),
        }
    }

    pub fn delete_preset(&mut self, name: &str) {
        self.presets.retain(|p| p.name != name);
    }
}

fn lenient_presets<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Preset>, D::Error> {
    let toml::Value::Array(entries) = toml::Value::deserialize(d)? else {
        log::warn!("bulk_rename.presets is not a list; ignored");
        return Ok(Vec::new());
    };
    Ok(entries.into_iter().filter_map(parse_preset).collect())
}

fn parse_preset(entry: toml::Value) -> Option<Preset> {
    match entry.try_into::<Preset>() {
        Ok(preset) if !preset.name.trim().is_empty() => Some(preset),
        Ok(_) => {
            log::warn!("bulk rename preset without a name dropped");
            None
        }
        Err(err) => {
            log::warn!("invalid bulk rename preset dropped: {err}");
            None
        }
    }
}

fn lenient_chain<'de, D: Deserializer<'de>>(d: D) -> Result<Chain, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(value.try_into::<Chain>().unwrap_or_else(|err| {
        log::warn!("invalid last bulk rename chain dropped: {err}");
        Chain::default()
    }))
}
