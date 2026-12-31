//! Sync against a server that lists ROMs whose files are gone, or that fails
//! part of the way.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use irori_core::{EventBus, Store as _};
use irori_settings_schema::AppSettings;
use irori_test_server::{Resp, TestServer};
use serde_json::json;

use super::state::RommConnectInput;
use crate::EmulationStore;

async fn connected_store(dir: &Path, server: &TestServer) -> Arc<EmulationStore> {
    let store = EmulationStore::with_dirs(
        EventBus::new(),
        Arc::new(|| {
            Arc::new(AppSettings {
                romm: true,
                ..Default::default()
            })
        }),
        dir.join("config"),
        dir.join("cache"),
    );
    store.init().await.unwrap();
    store
        .connect_romm(RommConnectInput {
            server_url: server.base(),
            api_token: "rmm_missing_files".into(),
            pinned_cert_sha256: None,
            allow_insecure_remote: false,
        })
        .await
        .unwrap();
    store
}

fn library_ids(store: &EmulationStore) -> BTreeSet<u64> {
    let catalog = store.romm.catalog.read();
    let metas = catalog.entries.iter().filter_map(|e| e.romm.as_ref());
    metas.map(|m| m.rom_id).collect()
}

fn platforms() -> Resp {
    Resp::json(json!([
        {"id": 1, "slug": "snes", "fs_slug": "snes", "name": "SNES", "rom_count": 3}
    ]))
}

#[tokio::test]
async fn sync_leaves_out_roms_missing_from_the_server_but_keeps_downloaded_ones() {
    let gone = Arc::new(AtomicBool::new(false));
    let gone_srv = gone.clone();
    let server = TestServer::start(move |req| match req.path.as_str() {
        "/api/users/me" => Resp::json(json!({"id": 1, "username": "alice"})),
        "/api/platforms" => platforms(),
        p if p.starts_with("/api/roms?") => {
            let missing = gone_srv.load(Ordering::Relaxed);
            Resp::json(json!({
                "items": [
                    {"id": 1, "platform_id": 1, "name": "Present", "fs_name": "a.sfc",
                     "missing_from_fs": false},
                    {"id": 2, "platform_id": 1, "name": "Never downloaded", "fs_name": "b.sfc",
                     "missing_from_fs": missing},
                    {"id": 3, "platform_id": 1, "name": "Downloaded", "fs_name": "c.sfc",
                     "missing_from_fs": missing}
                ],
                "total": 3, "limit": 200, "offset": 0
            }))
        }
        _ => Resp::status(404),
    });
    let dir = crate::tests::test_dir("romm-missing-files");
    let store = connected_store(&dir, &server).await;
    store.sync_romm().await.unwrap();
    assert_eq!(library_ids(&store), BTreeSet::from([1, 2, 3]));

    let rom_file = dir.join("c.sfc");
    std::fs::write(&rom_file, b"rom").unwrap();
    for entry in &mut store.romm.catalog.write().entries {
        if let Some(meta) = entry.romm.as_mut().filter(|m| m.rom_id == 3) {
            meta.installed = true;
            entry.path = rom_file.clone();
        }
    }

    gone.store(true, Ordering::Relaxed);
    store.sync_romm().await.unwrap();
    assert_eq!(library_ids(&store), BTreeSet::from([1, 3]));

    // The file is back on the server, and so is the game.
    gone.store(false, Ordering::Relaxed);
    store.sync_romm().await.unwrap();
    assert_eq!(library_ids(&store), BTreeSet::from([1, 2, 3]));
}

#[tokio::test]
async fn sync_survives_a_passing_failure_and_a_lasting_one_keeps_the_library() {
    let failures = Arc::new(AtomicUsize::new(0));
    let failures_srv = failures.clone();
    let server = TestServer::start(move |req| match req.path.as_str() {
        "/api/users/me" => Resp::json(json!({"id": 1, "username": "alice"})),
        "/api/platforms" => platforms(),
        p if p.starts_with("/api/roms?") => {
            let fails = failures_srv
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                .is_ok();
            if fails {
                return Resp::status(504);
            }
            Resp::json(json!({
                "items": [{"id": 1, "platform_id": 1, "name": "Present", "fs_name": "a.sfc"}],
                "total": 1, "limit": 200, "offset": 0
            }))
        }
        _ => Resp::status(404),
    });
    let dir = crate::tests::test_dir("romm-flaky-server");
    let store = connected_store(&dir, &server).await;

    failures.store(1, Ordering::Relaxed);
    store.sync_romm().await.unwrap();
    assert_eq!(library_ids(&store), BTreeSet::from([1]));
    assert_eq!(store.romm_status().last_error, None);

    failures.store(usize::MAX, Ordering::Relaxed);
    store.sync_romm().await.unwrap_err();
    assert_eq!(library_ids(&store), BTreeSet::from([1]));
    assert!(store.romm_status().last_error.is_some());
}
