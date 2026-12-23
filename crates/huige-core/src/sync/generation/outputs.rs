//! Durable hand-off between a provider response, the local gallery, and the
//! separate billing ledger. Publishing and replaying never call a provider.
use super::*;
use crate::gallery::{Gallery, GalleryItem};
use ring::digest::{Context, SHA256, digest};
use std::io::Read;

const MAX_OUTPUT: usize = 32 * 1024 * 1024;
const OUTPUTS_PER_REQUEST: u32 = 16;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GenerationOutput {
    pub ordinal: u32,
    /// None means staged locally and still needs image validation/publication.
    pub managed_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    id: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Character {
    positive: String,
    negative: String,
    x: Option<f64>,
    y: Option<f64>,
}
fn safe_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.: ".contains(&b))
}

pub(super) fn normalize_details(raw: &str) -> Result<String> {
    if raw.len() > 256 * 1024 {
        return Err(invalid());
    }
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|_| invalid())?;
    let object = value.as_object().ok_or_else(invalid)?;
    for (k, v) in object {
        let ok = match k.as_str() {
            "source" => matches!(v.as_str(), Some("gui" | "assistant" | "mcp")),
            "service" | "channel" | "image_size" | "aspect_ratio" | "quality" | "output_format"
            | "sampler" | "noise_schedule" => v.is_null() || v.as_str().is_some_and(safe_word),
            "width" | "height" | "steps" | "seed" => {
                v.is_null() || v.as_u64().is_some_and(|n| u32::try_from(n).is_ok())
            }
            "guidance" => v.is_null() || v.as_f64().is_some_and(|f| f.is_finite()),
            "characters" => {
                let list: Vec<Character> =
                    serde_json::from_value(v.clone()).map_err(|_| invalid())?;
                list.len() <= 22
                    && list.iter().all(|c| {
                        c.positive.len() <= 65_536
                            && c.negative.len() <= 65_536
                            && !c.positive.contains('\0')
                            && !c.negative.contains('\0')
                            && match (c.x, c.y) {
                                (Some(x), Some(y)) => {
                                    (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)
                                }
                                (None, None) => true,
                                _ => false,
                            }
                    })
            }
            "input_assets" => {
                let assets: Vec<Asset> =
                    serde_json::from_value(v.clone()).map_err(|_| invalid())?;
                assets.len() <= 16
                    && assets.iter().all(|a| {
                        crate::gallery::mount::valid_managed_id(&a.id)
                            && a.sha256.len() == 64
                            && a.sha256
                                .bytes()
                                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                    })
            }
            _ => false,
        };
        if !ok {
            return Err(invalid());
        }
    }
    serde_json::to_string(&value).map_err(Error::other)
}

#[test]
fn validate_image_host_sources() {
    let mut details = serde_json::json!({
        "service":"novelai", "channel":"relay", "input_assets":[],
        "width":832, "height":1216, "steps":23, "guidance":5.0,
        "seed":42, "characters":[], "sampler":"k_euler_ancestral", "noise_schedule":"karras"
    });
    assert!(normalize_details(&details.to_string()).is_ok());
    for host in ["gui", "assistant", "mcp"] {
        details["source"] = host.into();
        let saved = normalize_details(&details.to_string()).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&saved).unwrap(), details);
    }
    for invalid in [serde_json::json!("unknown"), serde_json::Value::Null, serde_json::json!(12)] {
        details["source"] = invalid;
        assert!(normalize_details(&details.to_string()).is_err());
    }
}

impl Store {
    /// Bind host-built, sanitized image settings and consent-bound input hashes.
    /// This is not an authorization grant. Reusing an operation with changed
    /// settings fails even when another client already claimed or saved it.
    pub fn bind_generation_details(
        &mut self,
        key: &GenerationKey,
        details_json: &str,
    ) -> Result<()> {
        let details = normalize_details(details_json)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let (_, state) = existing(&tx, key)?;
        let old: Option<String> = tx
            .query_row(
                "SELECT details FROM generation_details WHERE operation_id=?",
                [&key.operation_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(Error::other)?;
        if let Some(old) = old {
            return if old == details {
                Ok(())
            } else {
                Err(conflict())
            };
        }
        if state.phase != GenerationPhase::Queued {
            return Err(conflict());
        }
        tx.execute(
            "INSERT INTO generation_details(operation_id,details) VALUES(?,?)",
            params![key.operation_id, details],
        )
        .map_err(Error::other)?;
        tx.commit().map_err(Error::other)
    }

    pub fn generation_details(&self, key: &GenerationKey) -> Result<Option<String>> {
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        existing(&tx, key)?;
        tx.query_row(
            "SELECT details FROM generation_details WHERE operation_id=?",
            [&key.operation_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Error::other)?
        .map(|raw: String| normalize_details(&raw))
        .transpose()
    }

    /// Provider-supplied correlation only. This is neither a billing receipt
    /// nor authorization to retry. Arbitrary headers/URLs are not retained.
    pub fn record_generation_provider_receipt(
        &mut self,
        key: &GenerationKey,
        request_id: &str,
    ) -> Result<()> {
        if request_id.is_empty()
            || request_id.len() > 128
            || !request_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        {
            return Err(invalid());
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let (_, state) = existing(&tx, key)?;
        if !matches!(
            state.phase,
            GenerationPhase::AwaitingReceipt | GenerationPhase::Succeeded
        ) {
            return Err(conflict());
        }
        let n = tx.execute("UPDATE generation_details SET provider_request_id=? WHERE operation_id=? AND (provider_request_id IS NULL OR provider_request_id=?)",
            params![request_id,key.operation_id,request_id]).map_err(Error::other)?;
        if n != 1 {
            return Err(conflict());
        }
        tx.commit().map_err(Error::other)
    }

    pub fn generation_provider_receipt(&self, key: &GenerationKey) -> Result<Option<String>> {
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        existing(&tx, key)?;
        tx.query_row(
            "SELECT provider_request_id FROM generation_details WHERE operation_id=?",
            [&key.operation_id],
            |r| r.get(0),
        )
        .optional()
        .map(|row| row.flatten())
        .map_err(Error::other)
    }

    /// Stage the bounded encoded response before trying to publish it. The bytes
    /// are retained on save failure. Identical receipts are no-ops even after a
    /// restart; conflicting bytes for an ordinal never replace a user's image.
    pub fn stage_generation_output(
        &mut self,
        key: &GenerationKey,
        ordinal: u32,
        bytes: &[u8],
    ) -> Result<()> {
        self.stage_outputs(key, &[(ordinal, bytes)], false)
    }

    /// A single provider response is one receipt, even if it contains several
    /// images. Never expose a partly staged response as a complete result.
    pub fn stage_generation_outputs(
        &mut self,
        key: &GenerationKey,
        images: &[Vec<u8>],
    ) -> Result<()> {
        if images.is_empty() || images.len() > OUTPUTS_PER_REQUEST as usize {
            return Err(invalid());
        }
        let parts: Vec<_> = images
            .iter()
            .enumerate()
            .map(|(i, image)| (i as u32, image.as_slice()))
            .collect();
        self.stage_outputs(key, &parts, true)
    }
    fn stage_outputs(
        &mut self,
        key: &GenerationKey,
        parts: &[(u32, &[u8])],
        whole: bool,
    ) -> Result<()> {
        let mut sum = 0usize;
        let mut prepared = Vec::new();
        for &(ordinal, bytes) in parts {
            if ordinal >= OUTPUTS_PER_REQUEST || bytes.is_empty() || bytes.len() > MAX_OUTPUT {
                return Err(invalid());
            }
            sum = sum.checked_add(bytes.len()).ok_or_else(invalid)?;
            if sum > 2 * MAX_OUTPUT {
                return Err(invalid());
            }
            prepared.push((ordinal, bytes, digest(&SHA256, bytes)));
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let (_, status) = existing(&tx, key)?;
        let (prior_size, highest): (Option<u32>, Option<u32>) = tx
            .query_row(
                "SELECT max(batch_size),max(ordinal) FROM generation_outputs WHERE operation_id=?",
                [&key.operation_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Error::other)?;
        if let Some(n) = prior_size {
            if (whole && n as usize != parts.len()) || parts.iter().any(|(i, _)| *i >= n) {
                return Err(conflict());
            }
        }
        if whole && highest.is_some_and(|n| n as usize >= parts.len()) {
            return Err(conflict());
        }
        let batch_size = if whole {
            Some(parts.len() as u32)
        } else {
            prior_size
        };
        for (ordinal, bytes, sha) in prepared {
            let old: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT sha256 FROM generation_outputs WHERE operation_id=? AND ordinal=?",
                    params![key.operation_id, ordinal],
                    |r| r.get(0),
                )
                .optional()
                .map_err(Error::other)?;
            if let Some(old) = old {
                if old != sha.as_ref() {
                    return Err(conflict());
                }
                continue;
            }
            if status.phase != GenerationPhase::AwaitingReceipt {
                return Err(conflict());
            }
            tx.execute("INSERT INTO generation_outputs(operation_id,ordinal,token,sha256,pending,batch_size) VALUES(?,?,lower(hex(randomblob(16))),?,?,?)",params![key.operation_id,ordinal,sha.as_ref(),bytes,batch_size]).map_err(Error::other)?;
        }
        if whole && prior_size.is_none() && highest.is_some() {
            tx.execute("UPDATE generation_outputs SET batch_size=? WHERE operation_id=? AND batch_size IS NULL",params![batch_size,key.operation_id]).map_err(Error::other)?;
        }
        tx.commit().map_err(Error::other)
    }

    /// Recover only responses already staged locally. An uncertain network
    /// claim with no bytes is never interpreted as an instruction to dispatch.
    pub fn pending_generation_saves(
        &self,
        project: &str,
        session: &str,
        limit: usize,
    ) -> Result<Vec<GenerationKey>> {
        if !valid_id(project) || !valid_id(session) || limit > 128 {
            return Err(invalid());
        }
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        let mut query = tx
            .prepare(
                "SELECT DISTINCT o.operation_id FROM generation_outputs o
            JOIN generation_intents i USING(operation_id) WHERE o.managed_id IS NULL
            AND i.project_id=? AND i.session_id=? ORDER BY o.operation_id LIMIT ?",
            )
            .map_err(Error::other)?;
        let mut rows = query
            .query(params![project, session, limit as i64])
            .map_err(Error::other)?;
        let mut keys = Vec::new();
        while let Some(row) = rows.next().map_err(Error::other)? {
            let key = GenerationKey {
                project_id: project.into(),
                session_id: session.into(),
                operation_id: row.get(0).map_err(Error::other)?,
            };
            if existing(&tx, &key)?.1.phase != GenerationPhase::AwaitingReceipt {
                return Err(damaged());
            }
            keys.push(key);
        }
        Ok(keys)
    }

    /// Resolve an output's immutable generating intent within the specified
    /// authorized scope. Imported assets and assets from other sessions return None.
    pub fn generation_source(
        &self,
        project: &str,
        session: &str,
        managed_id: &str,
    ) -> Result<Option<GenerationIntent>> {
        if !crate::gallery::mount::valid_managed_id(managed_id)
            || !valid_id(project)
            || !valid_id(session)
        {
            return Err(invalid());
        }
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        let id:Option<String>=tx.query_row("SELECT o.operation_id FROM generation_outputs o JOIN generation_intents i USING(operation_id) WHERE managed_id=? AND project_id=? AND session_id=?",
            params![managed_id,project,session],|r|r.get(0)).optional().map_err(Error::other)?;
        id.map(|operation_id| {
            existing(
                &tx,
                &GenerationKey {
                    project_id: project.into(),
                    session_id: session.into(),
                    operation_id,
                },
            )
            .map(|(intent, _)| intent)
        })
        .transpose()
    }

    /// Enumerate only the outputs of this authorized project/session/operation.
    pub fn generation_outputs(&self, key: &GenerationKey) -> Result<Vec<GenerationOutput>> {
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        existing(&tx, key)?;
        let mut stmt = tx.prepare("SELECT ordinal,managed_id FROM generation_outputs WHERE operation_id=? ORDER BY ordinal").map_err(Error::other)?;
        stmt.query_map([&key.operation_id], |r| {
            Ok(GenerationOutput {
                ordinal: r.get(0)?,
                managed_id: r.get(1)?,
            })
        })
        .map_err(Error::other)?
        .collect::<rusqlite::Result<_>>()
        .map_err(Error::other)
    }

    /// Claim no network work. Decode, thumbnail, and publish outside any DB
    /// writer transaction, including when recovering a previously received image.
    pub fn publish_generation_output(
        &mut self,
        key: &GenerationKey,
        ordinal: u32,
        gallery: &Gallery,
    ) -> Result<GalleryItem> {
        let (token, sha, bytes, published) = {
            let tx = self.0.unchecked_transaction().map_err(Error::other)?;
            let (_, state) = existing(&tx, key)?;
            if !matches!(
                state.phase,
                GenerationPhase::AwaitingReceipt | GenerationPhase::Succeeded
            ) {
                return Err(conflict());
            }
            tx.query_row("SELECT token,sha256,pending,managed_id FROM generation_outputs WHERE operation_id=? AND ordinal=?",
                params![key.operation_id,ordinal],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Vec<u8>>(1)?,r.get::<_,Option<Vec<u8>>>(2)?,r.get::<_,Option<String>>(3)?))).optional().map_err(Error::other)?.ok_or(ErrorKind::NotFound)?
        };
        if let Some(id) = published {
            let item = gallery.managed_item(&id)?;
            let mut file = std::fs::File::open(&item.original)?.take((MAX_OUTPUT + 1) as u64);
            let mut hash = Context::new(&SHA256);
            let mut buf = [0u8; 16 * 1024];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            if file.limit() == 0 || hash.finish().as_ref() != sha.as_slice() {
                return Err(damaged());
            }
            return Ok(item);
        }
        let bytes = bytes.ok_or_else(damaged)?;
        if bytes.len() > MAX_OUTPUT || digest(&SHA256, &bytes).as_ref() != sha {
            return Err(damaged());
        }
        let item = gallery.publish_received(&token, &bytes)?;
        let id = gallery.managed_id(&item)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let (_, state) = existing(&tx, key)?;
        if !matches!(
            state.phase,
            GenerationPhase::AwaitingReceipt | GenerationPhase::Succeeded
        ) {
            return Err(conflict());
        }
        let n = tx.execute("UPDATE generation_outputs SET pending=NULL,managed_id=? WHERE operation_id=? AND ordinal=? AND token=? AND sha256=? AND (managed_id IS NULL OR managed_id=?)",
            params![id,key.operation_id,ordinal,token,sha,id]).map_err(Error::other)?;
        if n != 1 {
            return Err(damaged());
        }
        tx.commit().map_err(Error::other)?;
        Ok(item)
    }
}
