use std::path::Path;

use polyio::ZipEntryCursor;
use serde::Deserialize;

use super::{ModpackContents, ModpackManifest};
use crate::error::ContentResult;
use crate::packages::PackageError;
use oneclient_common::domain::GameLoader;

const MMC_PACK: &str = "mmc-pack.json";
const INSTANCE_CFG: &str = "instance.cfg";

#[derive(Deserialize)]
struct MmcPack {
    #[serde(default)]
    components: Vec<MmcComponent>,
}

#[derive(Deserialize)]
struct MmcComponent {
    #[serde(default)]
    uid: String,
    #[serde(default)]
    version: Option<String>,
}

fn find_mmc_entry(names: &[String]) -> Option<(String, String)> {
    let mut candidates: Vec<(usize, String, String)> = names
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            if norm == MMC_PACK {
                Some((0, String::new(), raw.clone()))
            } else if let Some(prefix) = norm.strip_suffix(&format!("/{MMC_PACK}")) {
                let depth = prefix.matches('/').count() + 1;
                if depth <= 1 {
                    Some((depth, format!("{prefix}/"), raw.clone()))
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect();
    candidates.sort_by_key(|(depth, _, _)| *depth);
    candidates.into_iter().next().map(|(_, prefix, entry)| (prefix, entry))
}

pub(super) async fn is_prism_archive(path: &Path) -> ContentResult<bool> {
    let cursor = ZipEntryCursor::open(path, |name| {
        let norm = name.replace('\\', "/");
        norm == MMC_PACK || norm.ends_with(&format!("/{MMC_PACK}"))
    })
    .await?;
    Ok(find_mmc_entry(cursor.names()).is_some())
}

pub(super) async fn parse(path: &Path) -> ContentResult<ModpackManifest> {
    let mut cursor = ZipEntryCursor::open(path, |name| {
        let norm = name.replace('\\', "/");
        norm == MMC_PACK
            || norm.ends_with(&format!("/{MMC_PACK}"))
            || norm == INSTANCE_CFG
            || norm.ends_with(&format!("/{INSTANCE_CFG}"))
            || norm.contains("minecraft/")
    })
    .await?;

    let (root_prefix, mmc_entry) = find_mmc_entry(cursor.names())
        .ok_or(PackageError::UnsupportedModpackFormat)?;

    let mmc_bytes = cursor.read(&mmc_entry).await?;
    let mmc: MmcPack = serde_json::from_slice(&mmc_bytes)
        .map_err(|_| PackageError::UnsupportedModpackFormat)?;

    let mc_version = mmc
        .components
        .iter()
        .find(|c| c.uid == "net.minecraft")
        .and_then(|c| c.version.clone())
        .filter(|v| !v.is_empty())
        .ok_or(PackageError::UnsupportedModpackFormat)?;

    let (loader, loader_version) = detect_loader(&mmc.components);

    let cfg_entry = format!("{root_prefix}{INSTANCE_CFG}");
    let cfg_text = if cursor.names().iter().any(|n| n.replace('\\', "/") == cfg_entry) {
        cursor
            .read(&cfg_entry)
            .await
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    } else {
        None
    };

    let mut name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Prism Instance")
        .to_string();
    let mut version = "1.0.0".to_string();
    let mut summary = None;

    if let Some(cfg) = cfg_text {
        for line in cfg.lines() {
            let line = line.trim();
            if let Some(val) = line.strip_prefix("name=")
                && !val.trim().is_empty()
            {
                name = val.trim().to_string();
            } else if let Some(val) = line.strip_prefix("ExportVersion=")
                && !val.trim().is_empty()
            {
                version = val.trim().to_string();
            } else if let Some(val) = line.strip_prefix("notes=")
                && !val.trim().is_empty()
            {
                summary = Some(val.trim().to_string());
            }
        }
    }

    let mc_prefix = format!("{root_prefix}minecraft/");
    let dot_mc_prefix = format!("{root_prefix}.minecraft/");
    let override_prefixes = if cursor.names().iter().any(|n| n.replace('\\', "/").starts_with(&mc_prefix)) {
        vec![mc_prefix]
    } else if cursor.names().iter().any(|n| n.replace('\\', "/").starts_with(&dot_mc_prefix)) {
        vec![dot_mc_prefix]
    } else {
        vec![root_prefix]
    };

    Ok(ModpackManifest {
        name,
        version,
        summary,
        mc_version,
        loader,
        loader_version,
        contents: ModpackContents::default(),
        override_prefixes,
    })
}

fn detect_loader(components: &[MmcComponent]) -> (GameLoader, Option<String>) {
    for (uid, loader) in [
        ("net.fabricmc.fabric-loader", GameLoader::Fabric),
        ("net.neoforged", GameLoader::NeoForge),
        ("net.minecraftforge", GameLoader::Forge),
        ("org.quiltmc.quilt-loader", GameLoader::Quilt),
    ] {
        if let Some(comp) = components.iter().find(|c| c.uid == uid) {
            return (loader, comp.version.clone());
        }
    }
    (GameLoader::Vanilla, None)
}
