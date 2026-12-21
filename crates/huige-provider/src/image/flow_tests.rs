//! Offline integration: synthetic wire replies, real provider adapters, SQLite,
//! image decoders, file publication and restart. No API keys or network.
use super::{ImageService, parse_wire};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use huige_core::{
    gallery::{Gallery, GalleryKind},
    model::{Backend, Cost, CostUnit},
    prompt_writer::PromptModel,
    sync::{
        Origin, Store,
        generation::{Delivery, GenerationIntent, GenerationKey, GenerationPhase},
    },
};
use serde_json::json;
use std::fs;

// Four complete, locally constructed RGB PNGs (different pixels); not samples from any service.
const A: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgYuQAAAAsABT1vQI1AAAAAElFTkSuQmCC";
const B: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgYuIAAAAuABXi7tP3AAAAAElFTkSuQmCC";
const C: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgYuYAAAAwABaZECgkAAAAAElFTkSuQmCC";
const D: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgYuEAAAAyABcoNPJSAAAAAElFTkSuQmCC";

#[test]
fn three_wire_dialects_publish_their_own_originals_and_replay_without_regenerating()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("studio.sqlite");
    let cases = [
        (
            ImageService::NovelAi,
            "novelai",
            "nai-diffusion-4-5-full",
            json!({"images":[{"index":0,"seed":123,"image":A}]}),
            vec![A],
            None,
        ),
        (
            ImageService::GptImage,
            "gpt_image",
            "gpt-image-2.6-flare",
            json!({"created":154325,"output_format":"png","data":[{"b64_json":B}]}),
            vec![B],
            None,
        ),
        (
            ImageService::Gemini,
            "gemini",
            "gemini-3.1-flash-image",
            json!({"responseId":"gemini-local-replay-7","candidates":[{"finishReason":"STOP","content":{"role":"model","parts":[
              {"text":"Here are two outputs"},{"inlineData":{"mimeType":"image/png","data":C}},
              {"inlineData":{"mimeType":"image/png","data":D}}]}}]}),
            vec![C, D],
            Some("gemini-local-replay-7"),
        ),
    ];
    for (service, name, model, body, encoded, correlation_id) in cases {
        let is_nai = service == ImageService::NovelAi;
        let unit = if is_nai {
            CostUnit::ProviderCredits
        } else {
            CostUnit::UsdMicros
        };
        let cap = Cost { unit, amount: 11 };
        let parsed = parse_wire(service, &serde_json::to_vec(&body)?)?;
        assert_eq!(parsed.provider_request_id.as_deref(), correlation_id);
        let expected = encoded
            .iter()
            .map(|b| STANDARD.decode(b))
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(parsed.images, expected);

        let key = GenerationKey {
            project_id: "wire-offline".into(),
            session_id: "illustration".into(),
            operation_id: name.into(),
        };
        {
            let mut db = Store::open(&path)?;
            let prompt = db.prompt_snapshot()?;
            let order = GenerationIntent {
                key: key.clone(),
                focus_revision: 0,
                prompt_version: prompt.version,
                positive: prompt.positive,
                negative: prompt.negative,
                prompt_model: if is_nai {
                    PromptModel::NovelAi
                } else {
                    PromptModel::Natural
                },
                model_id: model.into(),
                backend: Backend::CloudApi,
                quote: Cost { unit, amount: 3 },
                credit_pool: is_nai.then(|| "offline-nai-account".into()),
            };
            db.queue_generation_with_details(
                &order,
                cap,
                Origin::Gui,
                &json!({"channel":"official","service":name}).to_string(),
            )?;
            // The test harness returns "unknown", not a fabricated billed amount or successful generation.
            db.dispatch_generation(&key, Origin::Gui, |_| Some(cap), |_| Delivery::Uncertain)?;
            db.stage_generation_outputs(&key, &parsed.images)?;
            if let Some(id) = parsed.provider_request_id.as_deref() {
                db.record_generation_provider_receipt(&key, id)?;
            }
        }
        // First restart: the complete staged batch must be recoverable and decodable.
        let originals = {
            let mut db = Store::open(&path)?;
            let gal = Gallery::new(temp.path().into());
            assert_eq!(db.generation_outputs(&key)?.len(), expected.len());
            let mut originals = vec![];
            for (i, bytes) in expected.iter().enumerate() {
                let item = db.publish_generation_output(&key, i as u32, &gal)?;
                assert_eq!((item.width, item.height), (1, 1));
                assert_eq!(fs::read(&item.original)?, *bytes);
                originals.push((gal.managed_id(&item)?, item.original));
            }
            originals
        };
        // Second restart/replayed receipt from another entrypoint: no provider dispatch, no duplicate asset.
        let mut db = Store::open(&path)?;
        let gal = Gallery::new(temp.path().into());
        let status = db.dispatch_generation(
            &key,
            Origin::Cli,
            |_| panic!("reapproval"),
            |_| panic!("resend"),
        )?;
        assert_eq!(status.phase, GenerationPhase::AwaitingReceipt);
        assert_eq!(status.charged, None);
        assert_eq!(
            db.generation_provider_receipt(&key)?.as_deref(),
            correlation_id
        );
        db.stage_generation_outputs(&key, &parsed.images)?;
        assert_eq!(db.generation_outputs(&key)?.len(), expected.len());
        for (i, (id, filename)) in originals.iter().enumerate() {
            let republished = db.publish_generation_output(&key, i as u32, &gal)?;
            assert_eq!(&republished.original, filename);
            assert_eq!(fs::read(&republished.original)?, expected[i]);
            assert_eq!(
                db.generation_outputs(&key)?[i].managed_id.as_ref(),
                Some(id)
            );
            let source = db
                .generation_source(&key.project_id, &key.session_id, id)?
                .expect("history must link to originating request");
            assert_eq!(source.model_id, model);
            assert_eq!(source.key.operation_id, name);
        }
    }
    let gal = Gallery::new(temp.path().into());
    assert_eq!(gal.list(GalleryKind::Output)?.items.len(), 4);
    Ok(())
}
