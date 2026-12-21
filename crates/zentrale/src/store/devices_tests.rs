use super::*;
use crate::store::test_store;

fn laptop() -> NewDevice {
    NewDevice {
        name: "laptop".into(),
        kind: DeviceKind::Laptop,
        os: "linux".into(),
        public_key: "KEY".into(),
        syncthing_id: "ST-1".into(),
        agent_version: "0.1.0".into(),
        syncthing_version: "v2.1.6".into(),
    }
}

#[tokio::test]
async fn a_code_enrolls_once_and_only_before_it_expires() {
    let (store, _dir) = test_store().await;
    store.create_enrollment("fresh", 100).await.unwrap();
    store.create_enrollment("old", 10).await.unwrap();

    assert_eq!(store.enroll("old", laptop(), 50).await.unwrap(), None);
    assert_eq!(store.enroll("unknown", laptop(), 50).await.unwrap(), None);
    let enrolled = store.enroll("fresh", laptop(), 50).await.unwrap().unwrap();
    assert!(enrolled.new);
    let device = enrolled.device;
    assert_eq!(device.name, "laptop");
    assert!(device.approved);
    assert_eq!(store.revision().await.unwrap(), 1);

    let mut again = laptop();
    again.public_key = "OTHER".into();
    assert_eq!(store.enroll("fresh", again, 60).await.unwrap(), None);
    assert_eq!(
        store.device_by_key("KEY").await.unwrap().map(|d| d.id),
        Some(device.id)
    );
}

#[tokio::test]
async fn a_known_key_with_a_fresh_code_gets_its_device_back() {
    let (store, _dir) = test_store().await;
    store.create_enrollment("first", 100).await.unwrap();
    store.create_enrollment("second", 100).await.unwrap();
    let device = store.enroll("first", laptop(), 1).await.unwrap().unwrap();

    let again = store.enroll("second", laptop(), 2).await.unwrap().unwrap();
    assert!(!again.new);
    assert_eq!(again.device.id, device.device.id);
    assert_eq!(store.revision().await.unwrap(), 1, "no new peer");
    assert_eq!(
        store.enrolled_device("second").await.unwrap(),
        Some(device.device.id.clone()),
        "the pairing dialog sees the code used"
    );
    assert_eq!(store.config().await.unwrap().devices.len(), 1);

    // A blocked device does not use up a code.
    let block = DeviceUpdate {
        approved: Some(false),
        ..DeviceUpdate::default()
    };
    store
        .update_device(&device.device.id, &block)
        .await
        .unwrap();
    store.create_enrollment("third", 100).await.unwrap();
    assert_eq!(store.enroll("third", laptop(), 3).await.unwrap(), None);
    assert_eq!(store.enrolled_device("third").await.unwrap(), None);
}

#[tokio::test]
async fn a_syncthing_id_belongs_to_one_device() {
    let (store, _dir) = test_store().await;
    for code in ["first", "second", "third"] {
        store.create_enrollment(code, 100).await.unwrap();
    }
    store.enroll("first", laptop(), 1).await.unwrap().unwrap();

    let mut copy = laptop();
    copy.public_key = "COPY".into();
    let refused = store.enroll("second", copy.clone(), 2).await;
    assert!(
        matches!(refused, Err(StoreError::Invalid(_))),
        "{refused:?}"
    );
    assert_eq!(store.config().await.unwrap().devices.len(), 1);

    copy.syncthing_id = "ST-2".into();
    let other = store
        .enroll("second", copy.clone(), 3)
        .await
        .unwrap()
        .unwrap();
    copy.syncthing_id = "ST-1".into();
    let refused = store.device_seen(&other.device.id, &copy, 4).await;
    assert!(
        matches!(refused, Err(StoreError::Invalid(_))),
        "{refused:?}"
    );
    assert_eq!(
        store.device(&other.device.id).await.unwrap().syncthing_id,
        "ST-2"
    );
}

#[tokio::test]
async fn only_a_new_syncthing_id_or_blocking_raises_the_revision() {
    let (store, _dir) = test_store().await;
    store.create_enrollment("code", 100).await.unwrap();
    let device = store
        .enroll("code", laptop(), 1)
        .await
        .unwrap()
        .unwrap()
        .device;

    assert!(!store.device_seen(&device.id, &laptop(), 2).await.unwrap());
    let mut fresh = laptop();
    fresh.syncthing_id = "ST-2".into();
    assert!(store.device_seen(&device.id, &fresh, 3).await.unwrap());
    assert_eq!(store.revision().await.unwrap(), 2);

    let rename = DeviceUpdate {
        name: Some("work".into()),
        ..DeviceUpdate::default()
    };
    assert_eq!(
        store.update_device(&device.id, &rename).await.unwrap().name,
        "work"
    );
    assert_eq!(store.revision().await.unwrap(), 2);

    let block = DeviceUpdate {
        approved: Some(false),
        ..DeviceUpdate::default()
    };
    assert!(
        !store
            .update_device(&device.id, &block)
            .await
            .unwrap()
            .approved
    );
    assert_eq!(store.revision().await.unwrap(), 3);

    store.set_applied(&device.id, 3, 4).await.unwrap();
    assert_eq!(store.device(&device.id).await.unwrap().applied_rev, Some(3));
}

#[tokio::test]
async fn a_phone_is_added_by_its_syncthing_id_without_a_key() {
    let (store, _dir) = test_store().await;
    store.create_enrollment("code", 100).await.unwrap();
    store.enroll("code", laptop(), 1).await.unwrap().unwrap();

    let phone = store.add_unmanaged("ST-PHONE", "Pixel", 5).await.unwrap();
    assert!(!phone.managed);
    assert_eq!(phone.kind, DeviceKind::Phone);
    assert_eq!(phone.os, "android");
    assert_eq!(phone.public_key, "syncthing:ST-PHONE");
    assert_eq!(phone.agent_version, "");
    assert!(phone.approved);
    assert_eq!(store.revision().await.unwrap(), 2, "a new peer for the hub");
    assert!(store.device_by_key("KEY").await.unwrap().unwrap().managed);

    let taken = store.add_unmanaged("ST-1", "copy", 6).await;
    assert!(matches!(taken, Err(StoreError::Invalid(_))), "{taken:?}");
    let twice = store.add_unmanaged("ST-PHONE", "again", 7).await;
    assert!(matches!(twice, Err(StoreError::Invalid(_))), "{twice:?}");
    assert_eq!(store.config().await.unwrap().devices.len(), 2);
}
