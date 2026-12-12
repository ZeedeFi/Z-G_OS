//! StorageList : systèmes de fichiers réels montés (lecture seule), via sysinfo.

use serde_json::{json, Map, Value};
use sysinfo::Disks;
use zos_acs::schema::Field;
use zos_acs::{registry, AcsError};
use zos_dispatch::Handler;
use zos_security::AccessLevel;

/// Types de systèmes de fichiers virtuels ou techniques, sans intérêt pour l'utilisateur.
/// Liste fermée : tout type absent est considéré comme réel.
const PSEUDO_FS: &[&str] = &[
    "autofs",
    "bpf",
    "binfmt_misc",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devpts",
    "devtmpfs",
    "efivarfs",
    "fusectl",
    "hugetlbfs",
    "mqueue",
    "nsfs",
    "proc",
    "pstore",
    "ramfs",
    "rpc_pipefs",
    "securityfs",
    "selinuxfs",
    "squashfs",
    "sysfs",
    "tmpfs",
    "tracefs",
];

/// Vrai si le système de fichiers est réel : type non virtuel et capacité non nulle.
pub fn is_real_filesystem(fs_type: &str, total_bytes: u64) -> bool {
    total_bytes > 0 && !PSEUDO_FS.contains(&fs_type)
}

pub struct StorageList;

impl Handler for StorageList {
    fn op(&self) -> &'static str {
        registry::OP_STORAGE_LIST
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::Public
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        let disks = Disks::new_with_refreshed_list();
        let list: Vec<Value> = disks
            .list()
            .iter()
            .filter(|d| {
                let fs = d.file_system().to_string_lossy();
                is_real_filesystem(&fs, d.total_space())
            })
            .map(|d| {
                let mut m = Map::new();
                m.insert(
                    registry::F_MOUNT.to_owned(),
                    json!(d.mount_point().to_string_lossy()),
                );
                m.insert(registry::F_TOTAL.to_owned(), json!(d.total_space()));
                m.insert(registry::F_AVAILABLE.to_owned(), json!(d.available_space()));
                Value::Object(m)
            })
            .collect();

        let mut data = Map::new();
        data.insert(registry::F_DISKS.to_owned(), Value::Array(list));
        Ok(Value::Object(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtre_les_pseudo_systemes() {
        assert!(!is_real_filesystem("tmpfs", 1 << 30));
        assert!(!is_real_filesystem("proc", 0));
        assert!(!is_real_filesystem("sysfs", 1 << 30));
        assert!(!is_real_filesystem("ext4", 0));
    }

    #[test]
    fn garde_les_systemes_reels() {
        assert!(is_real_filesystem("ext4", 1 << 30));
        assert!(is_real_filesystem("btrfs", 1 << 30));
        assert!(is_real_filesystem("xfs", 1 << 30));
    }
}
