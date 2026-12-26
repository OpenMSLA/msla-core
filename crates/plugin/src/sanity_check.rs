use crate::{LCDAdapter, PluginHost};
use anyhow::Result;

pub async fn sanity_check(host_instance: &PluginHost) -> Result<()> {
    // LCD Adapters check
    let lcd_adapters = host_instance.interface::<LCDAdapter>();
    let Some(lcd_adapters_some) = lcd_adapters else {
        anyhow::bail!("You must install a plugin for operating with the LCD matrix")
    };

    if lcd_adapters_some.get_feature_plugin_count() > 1 {
        anyhow::bail!("Detected two or more plugins with LCD feature. Are you sure?")
    }

    Ok(())
}
