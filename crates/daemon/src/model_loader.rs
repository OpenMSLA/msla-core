use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use crate::{PLUGIN_HOST, get_plugin_host};
use anyhow::Result;
use msla_core::{
    SUPPORTED_FILE_EXTENSIONS,
    model_parser::load_model_with_ext,
    types::model::Model,
};
use msla_plugin_system::ModelLoader;
use tempfile::tempdir;
use tracing::{error, info};

static SUPPORTED_FILE_EXTENSIONS_MAPPING: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();

/// Returns the lazily initialized map of supported file extensions to their associated extensions.
pub fn get_supported_file_extensions_mapping() -> &'static HashMap<String, Vec<String>> {
    // If someone not even smart (such as tests)) trying to call - init default
    SUPPORTED_FILE_EXTENSIONS_MAPPING.get_or_init(|| {
        let mut ext_map: HashMap<String, Vec<String>> = HashMap::new();
        for default_ext in SUPPORTED_FILE_EXTENSIONS {
            ext_map.insert(default_ext.to_string(), vec![]);
        }

        ext_map
    })
}

/// Asynchronously builds and stores a global map of file extensions to the plugin IDs that support them.
pub async fn fulfill_extension_mapping() {
    let mut ext_map: HashMap<String, Vec<String>> = HashMap::new();
    for default_ext in SUPPORTED_FILE_EXTENSIONS {
        ext_map.insert(default_ext.to_string(), vec![]);
    }

    if PLUGIN_HOST.get().is_none() {
        let _ = SUPPORTED_FILE_EXTENSIONS_MAPPING.set(ext_map);
        return;
    }

    let Some(iface) = get_plugin_host().interface::<ModelLoader>() else {
        let _ = SUPPORTED_FILE_EXTENSIONS_MAPPING.set(ext_map);
        return;
    };

    for (plugin_id, result) in iface.get_acceptable_extensions_all().await {
        let exts = match result {
            Ok(exts) => exts,
            Err(e) => {
                error!("Cannot get extensions from {plugin_id}: {e}");
                continue;
            },
        };

        for ext in exts {
            let ext = ext.trim_start_matches('.').to_ascii_lowercase();

            if ext.is_empty() {
                continue;
            }

            let loaders = ext_map.entry(ext).or_default();

            if !loaders.contains(&plugin_id) {
                loaders.push(plugin_id.clone());
            }
        }
    }

    let _ = SUPPORTED_FILE_EXTENSIONS_MAPPING.set(ext_map);
}

/// Loads a model from the given path by extracting its file extension and delegating to the extension-specific loader.
pub async fn load_model_wrapper(path: impl AsRef<std::path::Path>) -> Result<Arc<Model>> {
    let p = path.as_ref();
    let ext = p
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or(anyhow::anyhow!("Cannot determine model extension"))?;

    load_model_with_ext_wrapper(p, ext).await
}

/// Loads a model using the built-in loader, then falls back to plugins that support the given file extension.
pub async fn load_model_with_ext_wrapper(
    path: impl AsRef<std::path::Path>,
    ext: &str,
) -> Result<Arc<Model>> {
    let path = path.as_ref().to_path_buf();
    let builtin_error = match load_model_with_ext(&path, ext).await {
        Ok(model) => return Ok(model),
        Err(e) => e,
    };

    if PLUGIN_HOST.get().is_none() {
        error!("Plugin host noy inited (are you running a tests?)");
        return Err(builtin_error);
    }

    let Some(mut iface) = get_plugin_host().interface::<ModelLoader>() else {
        error!("No model loader installed, cannot open .{ext} file");
        return Err(builtin_error);
    };

    let mut last_error = builtin_error;
    let Some(loaders) = get_supported_file_extensions_mapping().get(ext) else {
        anyhow::bail!("No plugins that can handle .{ext} file");
    };

    for plugin_id in loaders {
        info!("Trying to load model \"{ext}\" via {plugin_id}");

        let working_dir = tempdir()?;
        match iface
            .parse_model_single(plugin_id, path.clone(), working_dir.path().to_path_buf())
            .await
        {
            Ok(Ok(m)) => {
                info!("Model loaded via {plugin_id}");
                return Ok(Arc::new(Model::new(
                    m.ir,
                    m.model_meta,
                    Arc::new(working_dir),
                    m.model_preview,
                )));
            },
            Ok(Err(e)) => {
                error!("Cannot load model via {plugin_id}: {e}");
                last_error = anyhow::anyhow!("{plugin_id}: {e}");
            },
            Err(e) => {
                error!("Cannot call {plugin_id}: {e}");
                last_error = anyhow::anyhow!("{plugin_id}: {e}");
            },
        }
    }

    Err(last_error)
}
