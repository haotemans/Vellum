//! A host-issued single-use capability. Its ID is the durable generation key.
use std::io::{Error, Result};

#[derive(Clone, Debug)]
pub struct Grant {
    pub provider: String,
    pub cap: u64,
    pub operation: String,
}

impl Grant {
    pub fn parse(raw: &str) -> Result<Self> {
        let bad = || Error::other("格式为 服务:单次费用上限:一次性授权编号");
        let mut parts = raw.split(':');
        let provider = parts.next().ok_or_else(bad)?;
        let cap = parts.next().ok_or_else(bad)?.parse::<u64>().map_err(|_| bad())?;
        let id = parts.next().ok_or_else(bad)?;
        if parts.next().is_some() || !matches!(provider, "novelai" | "gpt_image" | "gemini")
            || !(1..=i64::MAX as u64).contains(&cap) || !(1..=56).contains(&id.len())
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(bad());
        }
        Ok(Self { provider: provider.into(), cap, operation: format!("agent-once-{id}") })
    }

    pub fn check(&self, provider: &str, amount: u64) -> Result<()> {
        if provider != self.provider || amount == 0 || amount > self.cap {
            return Err(Error::other("服务不匹配或预留费用超过本次授权"));
        }
        Ok(())
    }
}

#[test]
fn grant_is_bounded_and_reuses_one_key() {
    let g = Grant::parse("novelai:10:test-1").unwrap();
    assert_eq!(g.operation, Grant::parse("gemini:20:test-1").unwrap().operation);
    assert!(g.check("novelai", 10).is_ok());
    assert!(g.check("novelai", 11).is_err());
    assert!(g.check("gemini", 1).is_err());
    for s in ["x:1:t","novelai:1:","novelai:0:t","novelai:1:../p","gemini:1:a:b"] {
        assert!(Grant::parse(s).is_err());
    }
}
