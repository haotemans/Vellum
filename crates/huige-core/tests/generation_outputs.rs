//! These tests exercise actual SQLite commits, filesystem publication, and
//! separate Store handles; the synthetic input is local, not a provider call.
use huige_core::{
    gallery::{Gallery, GalleryKind},
    model::{Backend, Cost, CostUnit},
    prompt_writer::PromptModel,
    sync::{Origin, Store, generation::*},
};
use rusqlite::Connection;
use std::{
    fs,
    io::{self, Cursor},
    path::Path,
    thread,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
fn usd(amount: u64) -> Cost {
    Cost {
        amount,
        unit: CostUnit::UsdMicros,
    }
}
fn order(db: &Store, id: &str) -> io::Result<GenerationIntent> {
    let snapshot = db.snapshot()?;
    Ok(GenerationIntent {
        key: GenerationKey {
            project_id: "art".into(),
            session_id: "illustration".into(),
            operation_id: id.into(),
        },
        focus_revision: 1,
        prompt_version: snapshot.version,
        positive: snapshot.text.positive,
        negative: snapshot.text.negative,
        prompt_model: PromptModel::Anima,
        model_id: "fixture".into(),
        backend: Backend::RustNative,
        quote: usd(7),
        credit_pool: None,
    })
}
fn claim(db: &mut Store, id: &str, cap: u64) -> io::Result<GenerationKey> {
    let order = order(db, id)?;
    db.queue_generation(&order, usd(cap), Origin::Gui)?;
    db.bind_generation_details(&order.key, r#"{"width":1024}"#)?;
    db.dispatch_generation(
        &order.key,
        Origin::Gui,
        |_| Some(usd(cap)),
        |_| Delivery::Uncertain,
    )?;
    Ok(order.key)
}
#[test]
fn activity_links_only_published_works_and_rejects_stale_marks() -> Result {
    use huige_core::sync::activity::Activity;
    let dir=tempfile::tempdir()?;
    let mut db=Store::open(&dir.path().join("projects/storyboard.sqlite"))?;
    let gallery=Gallery::new(dir.path().to_owned());
    let mut log=Activity::open(dir.path())?;
    let mut job=order(&db,"history")?;
    job.key.project_id="local-workbench".into();
    db.queue_generation(&job,usd(7),Origin::Gui)?;
    db.bind_generation_details(&job.key,r#"{"channel":"official","service":"novelai"}"#)?;
    db.dispatch_generation(&job.key,Origin::Gui,|_|Some(usd(7)),|_|Delivery::Uncertain)?;
    db.stage_generation_output(&job.key,0,&png(33)?)?;
    assert_eq!(log.snapshot(&db)?["images"][0]["works"],serde_json::json!([]));
    let published=db.publish_generation_output(&job.key,0,&gallery)?;
    let id=gallery.managed_id(&published)?;
    let version=log.mark(&db,&id,true,5,0,"gui")?;
    assert!(log.mark(&db,&id,false,2,0,"cli").is_err());
    let snap=Activity::open(dir.path())?.snapshot(&db)?;
    let call=&snap["images"][0];
    assert_eq!(call["works"][0]["id"],id);
    assert_eq!(call["works"][0]["mark"]["stars"],5);
    assert_eq!(call["channel"],"未记录");
    assert!(call["paid"].is_null());
    log.mark(&db,&id,false,3,version,"cli")?;
    assert_eq!(log.snapshot(&db)?["images"][0]["works"][0]["mark"]["stars"],3);
    use huige_core::agent_tools::studio::{studio_read_call, apply_asset_mark};
    use serde_json::json;
    let mark = studio_read_call(dir.path(),"huige_read_asset_mark",&json!({"assetId":id}))?;
    assert_eq!(mark["stars"],3);
    let edit = json!({"assetId":id,"favorite":true,"stars":4,"expectedVersion":mark["version"]});
    assert_eq!(apply_asset_mark(dir.path(), edit.clone(), Origin::Mcp)?["stars"],4);
    assert!(apply_asset_mark(dir.path(), edit, Origin::Agent).is_err());
    assert_eq!(log.snapshot(&db)?["images"][0]["works"][0]["mark"]["stars"],4);
    Ok(())
}

fn png(level: u8) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(12, 19, image::Rgb([level, 30, 80]))
        .write_to(&mut output, image::ImageFormat::Png)?;
    Ok(output.into_inner())
}

#[test]
fn restart_after_io_failure_publishes_without_resend_and_holds_unknown_cost() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("studio.sqlite");
    let bytes = png(27)?;
    let gal = Gallery::new(dir.path().into());
    let key = {
        let mut db = Store::open(&path)?;
        let key = claim(&mut db, "image_1", 7)?;
        db.record_generation_provider_receipt(&key, "req-synthetic-17")?;
        db.stage_generation_output(&key, 0, &bytes)?;
        db.stage_generation_output(&key, 0, &bytes)?;
        assert!(db.stage_generation_output(&key, 0, &png(28)?).is_err());
        let invalid = dir.path().join("invalid-target");
        fs::write(&invalid, "read-only stand-in")?;
        assert!(
            db.publish_generation_output(&key, 0, &Gallery::new(invalid))
                .is_err()
        );
        assert!(db.generation_outputs(&key)?[0].managed_id.is_none());
        assert!(
            db.reconcile_generation(&key, Delivery::NotSent, Origin::Cli)
                .is_err()
        );
        key
    };
    let mut reopened = Store::open(&path)?;
    assert_eq!(
        reopened.pending_generation_saves(&key.project_id, &key.session_id, 1)?[0].operation_id,
        key.operation_id
    );
    assert!(
        reopened
            .pending_generation_saves("another", &key.session_id, 128)?
            .is_empty()
    );
    assert!(
        reopened
            .pending_generation_saves(&key.project_id, &key.session_id, 129)
            .is_err()
    );
    let state = reopened.dispatch_generation(
        &key,
        Origin::Agent,
        |_| panic!("no reapproval"),
        |_| panic!("no resend"),
    )?;
    assert_eq!(state.phase, GenerationPhase::AwaitingReceipt);
    assert_eq!(state.charged, None);
    assert_eq!(
        reopened.generation_provider_receipt(&key)?.as_deref(),
        Some("req-synthetic-17")
    );
    let item = reopened.publish_generation_output(&key, 0, &gal)?;
    assert_eq!((item.width, item.height), (12, 19));
    assert_eq!(fs::read(&item.original)?, bytes);
    let id = gal.managed_id(&item)?;
    assert!(
        reopened
            .pending_generation_saves(&key.project_id, &key.session_id, 128)?
            .is_empty()
    );
    assert_eq!(gal.managed_item(&id)?.original, item.original);
    assert_eq!(
        reopened.publish_generation_output(&key, 0, &gal)?.original,
        item.original
    );
    assert_eq!(
        reopened.generation_outputs(&key)?[0].managed_id.as_deref(),
        Some(id.as_str())
    );
    let another = order(&reopened, "another")?;
    assert!(
        reopened
            .queue_generation(&another, usd(13), Origin::Gui)
            .is_err()
    );
    assert!(
        reopened
            .reconcile_generation(
                &key,
                Delivery::Succeeded {
                    output_id: "different".into(),
                    charged: usd(2)
                },
                Origin::Cli
            )
            .is_err()
    );
    reopened.reconcile_generation(
        &key,
        Delivery::Succeeded {
            output_id: id,
            charged: usd(2),
        },
        Origin::Cli,
    )?;
    reopened.queue_generation(&another, usd(9), Origin::Gui)?;
    assert_eq!(gal.list(GalleryKind::Output)?.items.len(), 1);
    let sql = Connection::open(path)?;
    assert_eq!(
        sql.query_row("SELECT count(pending) FROM generation_outputs", [], |r| r
            .get::<_, i64>(
            0
        ))?,
        0
    );
    fs::write(&item.original, png(28)?)?;
    assert!(reopened.publish_generation_output(&key, 0, &gal).is_err());
    Ok(())
}

#[test]
fn publication_crash_after_rename_adopts_exact_slot_not_another_generation() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("studio.sqlite");
    let gal = Gallery::new(dir.path().into());
    let mut db = Store::open(&path)?;
    let a = claim(&mut db, "a", 100)?;
    let b = claim(&mut db, "b", 100)?;
    let bytes = png(1)?;
    db.stage_generation_output(&a, 0, &bytes)?;
    let sql = Connection::open(&path)?;
    sql.execute_batch("CREATE TRIGGER inject_failure BEFORE UPDATE OF managed_id ON generation_outputs BEGIN SELECT RAISE(ABORT,'injected'); END")?;
    assert!(db.publish_generation_output(&a, 0, &gal).is_err());
    let before = gal.list(GalleryKind::Output)?.items[0].original.clone();
    assert!(db.generation_outputs(&a)?[0].managed_id.is_none());
    drop(db);
    sql.execute_batch("DROP TRIGGER inject_failure")?;
    let mut db = Store::open(&path)?;
    assert_eq!(before, db.publish_generation_output(&a, 0, &gal)?.original);
    for index in 0..2 {
        db.stage_generation_output(&b, index, &bytes)?;
        db.publish_generation_output(&b, index, &gal)?;
    }
    assert_ne!(before, db.publish_generation_output(&b, 0, &gal)?.original);
    assert_eq!(gal.list(GalleryKind::Output)?.items.len(), 3);
    assert_eq!(db.generation_outputs(&b)?.len(), 2);
    assert_eq!(db.generation_outputs(&a)?.len(), 1);
    let mut alien = a.clone();
    alien.project_id = "other".into();
    assert!(db.generation_outputs(&alien).is_err());
    assert!(db.stage_generation_output(&alien, 0, &bytes).is_err());
    assert!(db.publish_generation_output(&alien, 0, &gal).is_err());
    Ok(())
}

#[test]
fn inputs_are_immutable_sanitized_and_cannot_be_late_bound() -> Result {
    let temp = tempfile::tempdir()?;
    let mut db = Store::open(&temp.path().join("studio.sqlite"))?;
    let o = order(&db, "safe")?;
    db.queue_generation(&o, usd(7), Origin::Gui)?;
    for bad in [
        r#"{"headers":{"Authorization":"Bearer example"}}"#,
        r#"{"input_assets":[{"id":"../private","sha256":"fake"}]}"#,
        r#"{"characters":[{"positive":"ok","negative":"","x":0.5}]}"#,
        r#"{"channel":"https://example.test"}"#,
    ] {
        assert!(db.bind_generation_details(&o.key, bad).is_err());
    }
    let details = r#"{"input_assets":[],"width":1024,"image_size":"1K"}"#;
    db.bind_generation_details(&o.key, details)?;
    db.bind_generation_details(
        &o.key,
        r#"{"width":1024,"image_size":"1K","input_assets":[]}"#,
    )?;
    assert!(
        db.bind_generation_details(&o.key, r#"{"width":1536}"#)
            .is_err()
    );
    assert!(db.generation_details(&o.key)?.unwrap().contains("1024"));
    assert!(db.stage_generation_output(&o.key, 0, &png(2)?).is_err());
    db.dispatch_generation(
        &o.key,
        Origin::Gui,
        |_| Some(usd(7)),
        |_| Delivery::Uncertain,
    )?;
    assert!(db.bind_generation_details(&o.key, r#"{}"#).is_err());
    assert!(
        db.record_generation_provider_receipt(&o.key, "Bearer abc")
            .is_err()
    );
    db.record_generation_provider_receipt(&o.key, "req_1")?;
    db.record_generation_provider_receipt(&o.key, "req_1")?;
    assert!(
        db.record_generation_provider_receipt(&o.key, "req_2")
            .is_err()
    );
    assert!(db.stage_generation_output(&o.key, 16, &png(2)?).is_err());
    db.stage_generation_output(&o.key, 0, b"not an image")?;
    assert!(
        db.publish_generation_output(&o.key, 0, &Gallery::new(temp.path().into()))
            .is_err()
    );
    assert!(db.generation_outputs(&o.key)?[0].managed_id.is_none());
    Ok(())
}

#[test]
fn concurrent_save_replays_do_not_duplicate_gallery_records() -> Result {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let path = root.join("studio.sqlite");
    let mut db = Store::open(&path)?;
    let key = claim(&mut db, "concurrent", 7)?;
    db.stage_generation_output(&key, 0, &png(9)?)?;
    let open_save = |path: &Path, root: &Path, key: &GenerationKey| -> io::Result<_> {
        Store::open(path)?
            .publish_generation_output(key, 0, &Gallery::new(root.into()))
            .map(|i| i.original)
    };
    let (a, b) = thread::scope(|s| {
        let a = s.spawn(|| open_save(&path, &root, &key));
        let b = s.spawn(|| open_save(&path, &root, &key));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(a?, b?);
    assert_eq!(Gallery::new(root).list(GalleryKind::Output)?.items.len(), 1);
    Ok(())
}

#[test]
fn freeze_is_atomic_and_multi_output_failure_rolls_back_entire_reply() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("studio.sqlite");
    let mut db = Store::open(&path)?;
    let intent = order(&db, "batch")?;
    let key = &intent.key;
    assert!(
        db.queue_generation_with_details(&intent, usd(7), Origin::Gui, r#"{"credential":"no"}"#)
            .is_err()
    );
    assert!(db.generation(key).is_err());
    db.queue_generation_with_details(&intent, usd(7), Origin::Gui, r#"{"width":512}"#)?;
    assert!(
        db.queue_generation_with_details(&intent, usd(7), Origin::Agent, r#"{"width":1024}"#)
            .is_err()
    );
    db.dispatch_generation(key, Origin::Gui, |_| Some(usd(7)), |_| Delivery::Uncertain)?;
    let sql = Connection::open(&path)?;
    sql.execute_batch("CREATE TRIGGER second_failure BEFORE INSERT ON generation_outputs WHEN NEW.ordinal=1 BEGIN SELECT RAISE(ABORT,'simulated disk error'); END")?;
    let images = vec![png(1)?, png(2)?];
    assert!(db.stage_generation_outputs(key, &images).is_err());
    assert!(db.generation_outputs(key)?.is_empty());
    sql.execute_batch("DROP TRIGGER second_failure")?;
    db.stage_generation_outputs(key, &images)?;
    db.stage_generation_outputs(key, &images)?;
    assert!(db.stage_generation_outputs(key, &images[..1]).is_err());
    assert!(db.stage_generation_output(key, 2, &png(3)?).is_err());
    assert!(
        db.stage_generation_outputs(key, &[png(1)?, png(2)?, png(3)?])
            .is_err()
    );
    let gal = Gallery::new(dir.path().into());
    let item = db.publish_generation_output(key, 1, &gal)?;
    let id = gal.managed_id(&item)?;
    assert!(
        db.generation_source("elsewhere", &key.session_id, &id)?
            .is_none()
    );
    assert_eq!(
        db.generation_source(&key.project_id, &key.session_id, &id)?
            .unwrap()
            .key
            .operation_id,
        key.operation_id
    );
    Ok(())
}

#[test]
fn process_exit_after_receipt_recovers_saved_bytes_without_network() -> Result {
    const CHILD: &str = "HUIGE_TEST_CRASH_AFTER_RECEIPT";
    if let Some(path) = std::env::var_os(CHILD) {
        let mut writer = Store::open(Path::new(&path))?;
        let key = claim(&mut writer, "child-job", 7)?;
        writer.stage_generation_outputs(&key, &[png(42)?])?;
        // Abruptly stop without normal teardown or running the gallery writer.
        std::process::exit(37)
    }
    let root = tempfile::tempdir()?;
    let path = root.path().join("studio.sqlite");
    let status = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "process_exit_after_receipt_recovers_saved_bytes_without_network",
        ])
        .env(CHILD, &path)
        .status()?;
    assert_eq!(status.code(), Some(37));
    let mut db = Store::open(&path)?;
    let key = order(&db, "child-job")?.key;
    assert_eq!(
        db.dispatch_generation(
            &key,
            Origin::Agent,
            |_| panic!("unexpected reapproval"),
            |_| panic!("unexpected redelivery")
        )?
        .phase,
        GenerationPhase::AwaitingReceipt
    );
    let gal = Gallery::new(root.path().into());
    let item = db.publish_generation_output(&key, 0, &gal)?;
    assert_eq!(fs::read(item.original)?, png(42)?);
    assert_eq!(gal.list(GalleryKind::Output)?.items.len(), 1);
    Ok(())
}
