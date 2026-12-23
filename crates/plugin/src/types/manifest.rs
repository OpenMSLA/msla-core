use crate::types::plugin_api::PluginType;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct PluginManifest<'a> {
    #[serde(borrow)]
    pub general_info: GeneralInfo<'a>,
}

#[derive(Deserialize)]
pub struct GeneralInfo<'a> {
    /// Plugin version (as increment)
    pub version: u16,

    /// Plugin id (e.g. ru.andcool.lcd.hdmi_adapter)
    #[serde(borrow)]
    pub plugin_id: &'a str,

    /// Used to identify plugin in system
    pub plugin_type: PluginType,
}
