use huige_core::novelai_compat::{
    estimate_langbai_points, parse_prompt_tokens, reject_forbidden_yesnai_fields, resolve_model_id,
    serialize_prompt_tokens, validate_plan, CompatError, GenerationPlan, NovelAiEffort,
    NovelAiGateway, NovelAiModel, NovelAiOperation,
};

fn base_plan(gateway: NovelAiGateway, model: NovelAiModel) -> GenerationPlan {
    GenerationPlan {
        gateway,
        model,
        effort: NovelAiEffort::High,
        operation: NovelAiOperation::TextToImage,
        width: 832,
        height: 1216,
        steps: 28,
        n_samples: 1,
        precise_ref_count: 0,
        vibe_count: 0,
    }
}

#[test]
fn langbai_maps_v5_medium_and_enforces_single_sample_and_vibe_rules() {
    let mut plan = base_plan(NovelAiGateway::Langbai, NovelAiModel::V5Full);
    plan.effort = NovelAiEffort::Medium;
    plan.steps = 14;
    assert_eq!(
        validate_plan(&plan),
        Ok("nai-diffusion-5-full-medium")
    );
    assert_eq!(estimate_langbai_points(&plan), Some(20));

    // V5 Medium rejects >14 steps and rejects Precise Reference.
    plan.steps = 28;
    assert_eq!(
        validate_plan(&plan),
        Err(CompatError::StepsExceedLimit { max: 14 })
    );
    plan.steps = 14;
    plan.precise_ref_count = 1;
    assert_eq!(
        validate_plan(&plan),
        Err(CompatError::LangbaiV5MediumOrInpaintPreciseRefUnsupported)
    );

    // V5 Full supports Precise Reference (+60 pts/img) but rejects Vibe.
    let mut v5_full = base_plan(NovelAiGateway::Langbai, NovelAiModel::V5Full);
    v5_full.precise_ref_count = 2;
    assert_eq!(validate_plan(&v5_full), Ok("nai-diffusion-5-full"));
    assert_eq!(estimate_langbai_points(&v5_full), Some(35 + 120));

    v5_full.precise_ref_count = 0;
    v5_full.vibe_count = 1;
    assert_eq!(
        validate_plan(&v5_full),
        Err(CompatError::LangbaiV5VibeUnsupported)
    );

    // Single-sample limit.
    let mut v45 = base_plan(NovelAiGateway::Langbai, NovelAiModel::V45Full);
    v45.n_samples = 2;
    assert_eq!(
        validate_plan(&v45),
        Err(CompatError::SamplesExceedLimit { max: 1 })
    );
    v45.n_samples = 1;
    v45.vibe_count = 2;
    assert_eq!(validate_plan(&v45), Ok("nai-diffusion-4-5-full"));
    assert_eq!(estimate_langbai_points(&v45), Some(10 + 20));
}

#[test]
fn yesnai_enforces_v5_free_standard_and_strict_native_schema() {
    let mut v5 = base_plan(NovelAiGateway::YesNovelAi, NovelAiModel::V5Full);
    assert_eq!(validate_plan(&v5), Ok("nai-diffusion-5-full"));

    // Any extra mode, steps > 28, n_samples > 1, or references are rejected on YesNAI V5.
    v5.steps = 30;
    assert_eq!(validate_plan(&v5), Err(CompatError::YesNaiV5StandardOnly));

    v5.steps = 28;
    v5.precise_ref_count = 1;
    assert_eq!(validate_plan(&v5), Err(CompatError::YesNaiV5StandardOnly));

    v5.precise_ref_count = 0;
    v5.operation = NovelAiOperation::ImageToImage;
    assert_eq!(validate_plan(&v5), Err(CompatError::YesNaiV5StandardOnly));

    // V4.5 allows multi-sample, inpaint, and references.
    let mut v45 = base_plan(NovelAiGateway::YesNovelAi, NovelAiModel::V45Full);
    v45.operation = NovelAiOperation::Inpaint;
    v45.n_samples = 4;
    v45.precise_ref_count = 1;
    assert_eq!(
        validate_plan(&v45),
        Ok("nai-diffusion-4-5-full-inpainting")
    );

    // Strict alias rejection.
    assert_eq!(
        reject_forbidden_yesnai_fields(&["width", "height", "controlnet"]),
        Err(CompatError::ForbiddenNativeField("controlnet"))
    );
    assert_eq!(
        reject_forbidden_yesnai_fields(&["width", "height", "v4_prompt"]),
        Ok(())
    );
}

#[test]
fn official_supports_full_v5_and_prompt_token_weight_roundtrip() {
    let mut plan = base_plan(NovelAiGateway::Official, NovelAiModel::V5Full);
    plan.n_samples = 4;
    plan.precise_ref_count = 2;
    assert_eq!(
        resolve_model_id(
            NovelAiGateway::Official,
            NovelAiModel::V5Full,
            NovelAiEffort::Medium,
            NovelAiOperation::TextToImage
        ),
        "nai-diffusion-5-full"
    );
    assert_eq!(validate_plan(&plan), Ok("nai-diffusion-5-full"));

    let mut tokens = parse_prompt_tokens("1.15::artist:ask_(askzy)::, 1girl, 0.80::mika_pikazo::");
    assert_eq!(tokens.len(), 3);
    assert!((tokens[0].weight - 1.15).abs() < 1e-4);
    assert_eq!(tokens[0].text, "artist:ask_(askzy)");
    assert!((tokens[1].weight - 1.0).abs() < 1e-4);
    tokens[1].weight = 1.25;
    tokens[2].weight = 1.0;
    assert_eq!(
        serialize_prompt_tokens(&tokens),
        "1.15::artist:ask_(askzy)::, 1.25::1girl::, mika_pikazo"
    );
}
