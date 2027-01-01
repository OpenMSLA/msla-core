use crate::{
    model_loader::{get_supported_file_extensions_mapping, load_model_wrapper},
    uart::packet::UARTPacket,
};
use anyhow::{Result, anyhow};
use msla_core::types::model::Model;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, OnceLock},
};
use tokio::{fs, sync::RwLock};
use tracing::info;

type FSType = OnceLock<Arc<RwLock<UsbFilesystem>>>;
static USB_FILESYSTEM: FSType = OnceLock::new();

pub struct UsbFilesystem {
    pub available: bool,
    pub file_index: HashMap<u16, FileEntry>,

    cached_model: Option<(u16, Arc<Model>)>,

    _inc: u16,
}

#[derive(Default, Debug, Clone)]
pub enum FileEntryType {
    #[default]
    File = 0,
    Dir = 1,
}

#[derive(Default, Debug)]
pub struct FileEntry {
    pub id: u16,
    pub parent_id: u16,
    pub path: PathBuf,
    pub file_size: u32,

    pub file_name: String,
    pub file_type: FileEntryType,

    pub children: Option<HashSet<u16>>,
}

impl UsbFilesystem {
    /// Creates new filesystem with provided path and inits store
    pub fn init(root: PathBuf) -> Result<()> {
        let mut hm = HashMap::new();
        hm.insert(0, FileEntry::new_root(root));

        USB_FILESYSTEM
            .set(Arc::new(RwLock::new(Self {
                file_index: hm,
                available: false,
                cached_model: None,
                _inc: 1,
            })))
            .map_err(|_| anyhow::anyhow!("USB filesystem is already initialized"))?;

        Ok(())
    }

    /// Gets already inited db
    pub fn get_filesystem() -> Option<Arc<RwLock<UsbFilesystem>>> {
        USB_FILESYSTEM.get().cloned()
    }

    /// Clears file index and inserts root
    pub fn reinit(&mut self, root: PathBuf) {
        info!("Reinit usb fs to {:?}", root);

        self.file_index.clear();
        self.file_index.insert(0, FileEntry::new_root(root.clone()));

        self._inc = 1;
    }

    /// Sets fs availability
    pub fn set_available(&mut self, available: bool) {
        self.available = available;
    }

    /// Traverses dir by provided id
    pub async fn dir_contents(&mut self, dir_id: u16) -> Result<(u16, HashSet<u16>)> {
        let Some(dir) = self.file_index.get(&dir_id) else {
            anyhow::bail!("Invalid directory id: index not found: {dir_id}");
        };

        if !matches!(dir.file_type, FileEntryType::Dir) {
            anyhow::bail!("Not a dir");
        }

        if let Some(ref children) = dir.children {
            return Ok((dir.parent_id, children.clone()));
        }

        let parent = dir.parent_id;
        let mut children: HashSet<u16> = HashSet::new();
        let mut reader = fs::read_dir(&dir.path).await?;
        while let Some(entry) = reader.next_entry().await? {
            let path = entry.path();
            let file_name = entry.file_name();
            let file_type = entry.file_type().await?;

            if file_type.is_file()
                && !path.extension().is_some_and(|ext| {
                    get_supported_file_extensions_mapping()
                        .contains_key(ext.to_string_lossy().as_ref())
                })
            {
                continue;
            }

            let t = if file_type.is_dir() {
                FileEntryType::Dir
            } else if file_type.is_file() {
                FileEntryType::File
            } else {
                continue;
            };

            let entry = FileEntry {
                file_name: file_name.to_string_lossy().to_string(),
                path: path.clone(),
                id: self._inc,
                parent_id: dir_id,
                file_type: t,
                file_size: entry.metadata().await?.len() as u32,

                children: None,
            };

            children.insert(self._inc);
            self.file_index.insert(self._inc, entry);

            self._inc += 1;
        }

        if let Some(d) = self.file_index.get_mut(&dir_id) {
            d.children = Some(children.clone());
        }

        Ok((parent, children))
    }

    /// Load model from fs and save cache
    pub async fn load_fs_model(&mut self, file_id: u16) -> Result<Arc<Model>> {
        if let Some(ref cm) = self.cached_model
            && cm.0 == file_id
        {
            return Ok(cm.1.clone());
        }

        let model_file = self
            .file_index
            .get(&file_id)
            .ok_or(anyhow!("Model not found"))?
            .path
            .clone();

        let model = load_model_wrapper(model_file).await?;

        // Save loaded model into cache
        self.cached_model = Some((file_id, model.clone()));

        Ok(model)
    }

    /// Invalidates cached model store
    pub async fn invalidate_model_cache(&mut self) {
        if let Some(mc) = self.cached_model.take() {
            drop(mc.1);
        }
    }
}

impl FileEntry {
    /// Creates new root entry
    pub fn new_root(path: PathBuf) -> Self {
        Self {
            file_name: "/".to_string(),
            id: 0,
            parent_id: 0,
            path,
            file_type: FileEntryType::Dir,
            file_size: 0,
            children: None,
        }
    }

    /// Serialize entry to a uart packet
    pub fn serialize_to(&self, packet: &mut UARTPacket) {
        packet.write_u16(self.id); // Entry id
        packet.write_u8(self.file_type.clone() as u8); // File type
        packet.write_u32(self.file_size); // File size
        packet.write_string(deunicode::deunicode(&self.file_name)); // File name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn filesystem(root: PathBuf) -> UsbFilesystem {
        UsbFilesystem {
            available: true,
            file_index: HashMap::from([(0, FileEntry::new_root(root))]),
            cached_model: None,
            _inc: 1,
        }
    }

    #[tokio::test]
    async fn indexes_supported_models_and_nested_directories() {
        let root = tempdir().unwrap();
        fs::create_dir(root.path().join("prints")).await.unwrap();
        fs::write(root.path().join("prints/layer.photon"), [1, 2, 3])
            .await
            .unwrap();
        fs::write(root.path().join("model.zip"), [1, 2])
            .await
            .unwrap();
        fs::write(root.path().join("notes.txt"), b"ignored")
            .await
            .unwrap();
        fs::write(root.path().join("README"), b"ignored")
            .await
            .unwrap();
        let mut usb = filesystem(root.path().to_owned());

        let (parent, entries) = usb.dir_contents(0).await.unwrap();
        assert_eq!(parent, 0);
        assert_eq!(entries.len(), 2);
        let by_name: HashMap<_, _> = entries
            .iter()
            .map(|id| {
                let entry = &usb.file_index[id];
                (entry.file_name.as_str(), entry)
            })
            .collect();
        let model = by_name["model.zip"];
        assert!(matches!(model.file_type, FileEntryType::File));
        assert_eq!(model.file_size, 2);
        let model_id = model.id;
        let prints = by_name["prints"];
        assert!(matches!(prints.file_type, FileEntryType::Dir));
        assert_eq!(prints.parent_id, 0);
        let prints_id = prints.id;

        let (parent, children) = usb.dir_contents(prints_id).await.unwrap();
        assert_eq!(parent, 0);
        assert_eq!(children.len(), 1);
        let layer = &usb.file_index[children.iter().next().unwrap()];
        assert_eq!(layer.file_name, "layer.photon");
        assert_eq!(layer.parent_id, prints_id);
        assert_eq!(layer.file_size, 3);
        assert!(usb.dir_contents(model_id).await.is_err());
        assert!(usb.dir_contents(u16::MAX).await.is_err());
        assert!(usb.load_fs_model(model_id).await.is_err());
    }

    #[tokio::test]
    async fn reinitializing_refreshes_directory_cache() {
        let root = tempdir().unwrap();
        let mut usb = filesystem(root.path().to_owned());
        assert!(usb.dir_contents(0).await.unwrap().1.is_empty());

        fs::write(root.path().join("added.zip"), []).await.unwrap();
        assert!(usb.dir_contents(0).await.unwrap().1.is_empty());

        usb.reinit(root.path().to_owned());
        let (_, entries) = usb.dir_contents(0).await.unwrap();
        let names: Vec<_> = entries
            .iter()
            .map(|id| usb.file_index[id].file_name.as_str())
            .collect();
        assert_eq!(names, ["added.zip"]);
    }

    #[tokio::test]
    async fn old_directory_ids_cannot_be_used_after_switching_usb_roots() {
        let root = tempdir().unwrap();
        fs::create_dir(root.path().join("prints")).await.unwrap();
        let mut usb = filesystem(root.path().to_owned());
        let (_, entries) = usb.dir_contents(0).await.unwrap();
        let id = *entries.iter().next().unwrap();
        assert!(usb.dir_contents(id).await.is_ok());

        let next = tempdir().unwrap();
        usb.reinit(next.path().to_owned());
        assert!(usb.dir_contents(id).await.is_err());
        assert!(usb.dir_contents(0).await.unwrap().1.is_empty());
    }

    #[test]
    fn file_entry_serializes_for_the_control_display() {
        let entry = FileEntry {
            id: 0x0102,
            file_size: 0x04030201,
            file_name: "café.zip".to_owned(),
            file_type: FileEntryType::File,
            ..Default::default()
        };
        let mut packet = UARTPacket::new_empty(0x42);
        entry.serialize_to(&mut packet);
        assert_eq!(
            packet.payload,
            b"\x02\x01\x00\x01\x02\x03\x04\x08\x00cafe.zip"
        );
    }
}
