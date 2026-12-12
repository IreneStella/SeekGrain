//! A narrow GGUF v3 compatibility check. Fingerprints are from the pinned ggml-org
//! pair. Converters may reorder fields/tensors or quantize them differently.
//! Tokenizer, Gemma layers, pooling, vision/audio preprocessing and tensor
//! dimensions must agree exactly. This does not authenticate the weights.
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, io::Read};

struct Header<'a>(&'a [u8]);
type Result<T> = std::result::Result<T, String>;
impl<'a> Header<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (v, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("GGUF truncated or header exceeds 24 MiB")?;
        self.0 = rest;
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn bytes(&mut self, limit: u64) -> Result<&'a [u8]> {
        let len = self.u64()?;
        if len > limit {
            return Err("GGUF string too long".into());
        }
        self.take(len as usize)
    }
    fn name(&mut self) -> Result<&'a str> {
        let key = std::str::from_utf8(self.bytes(256)?).map_err(|_| "Invalid GGUF key")?;
        if key.is_empty() || key.contains('\0') {
            return Err("Invalid GGUF name".into());
        }
        Ok(key)
    }
    fn value(&mut self, kind: u32, allow_array: bool) -> Result<()> {
        let bytes = match kind {
            0 | 1 | 7 => 1,
            2 | 3 => 2,
            4..=6 => 4,
            10..=12 => 8,
            8 => {
                self.bytes(1 << 20)?;
                return Ok(());
            }
            9 if allow_array => {
                let t = self.u32()?;
                let n = self.u64()?;
                if n > 600_000 {
                    return Err("Oversized GGUF array".into());
                }
                for _ in 0..n {
                    self.value(t, false)?;
                }
                return Ok(());
            }
            _ => return Err("Unsupported GGUF metadata type".into()),
        };
        self.take(bytes)?;
        Ok(())
    }
}
fn fingerprint(fields: BTreeMap<&str, &[u8]>) -> String {
    let mut h = Sha256::new();
    for (name, value) in fields {
        h.update(name.as_bytes());
        h.update([0]);
        h.update((value.len() as u64).to_le_bytes());
        h.update(value);
    }
    format!("{:x}", h.finalize())
}
pub fn inspect(file: &File) -> Result<(usize, u32)> {
    let mut data = Vec::new();
    file.take(24 << 20).read_to_end(&mut data).map_err(|e| e.to_string())?;
    parse(&data, file.metadata().map_err(|e| e.to_string())?.len())
}
fn parse(data: &[u8], size: u64) -> Result<(usize, u32)> {
    let mut h = Header(data);
    if h.take(4)? != b"GGUF" || h.u32()? != 3 {
        return Err("Expected GGUF v3".into());
    }
    let tensors = h.u64()?;
    let count = h.u64()?;
    if !matches!(tensors, 413 | 963) || count > 256 {
        return Err("Not an EmbeddingGemma 2 tensor set".into());
    }
    let mut fields = BTreeMap::new();
    for _ in 0..count {
        let name = h.name()?;
        let start = h.0;
        let kind = h.u32()?;
        h.value(kind, true)?;
        if fields.insert(name, &start[..start.len() - h.0.len()]).is_some() {
            return Err("Duplicate GGUF field".into());
        }
    }
    let read_string = |key| -> Result<&str> {
        let mut v = Header(fields.get(key).ok_or("Missing GGUF architecture/type")?);
        if v.u32()? != 8 {
            return Err("Bad GGUF type".into());
        }
        v.name()
    };
    let (slot, expected, shape) = match (read_string("general.architecture")?, read_string("general.type")?) {
        ("gemma-embedding2", "model") => (
            0,
            "96ee6ad730a84e4285b18d9f59123ae20c1ace046defb1e860a1a7d44f7d3a59",
            "8a630c77273b24f5b339d552ece2414c5af7a4afd6185ab823727e373283aae9",
        ),
        ("clip", "mmproj") => (
            1,
            "e6cfa3c5c0f8aa2ad95c4c5e167383d20c8827526cf845924f3f0dd09a0d7227",
            "1a39be9e3fec89938ced8db879582c25fda66dcd485a38516dca2ad28a5a8250",
        ),
        _ => return Err("Requires gemma-embedding2 + CLIP gemma4v/gemma4a".into()),
    };
    let mut quant = Header(fields.get("general.file_type").ok_or("GGUF quantization missing")?);
    if quant.u32()? != 4 {
        return Err("Invalid GGUF quantization".into());
    }
    let quant = quant.u32()?;
    if let Some(bytes) = fields.get("general.alignment") {
        let mut v = Header(bytes);
        if v.u32()? != 4 || v.u32()? != 32 {
            return Err("Unsupported GGUF alignment".into());
        }
    }
    fields.retain(|name, _| !name.starts_with("general.") && *name != "tokenizer.chat_template");
    if fingerprint(fields) != expected {
        return Err(if slot == 0 {
            "Incompatible tokenizer, pooling or 512 → 768 embedding parameters"
        } else {
            "Incompatible 512 projection, image or audio encoder"
        }
        .into());
    }
    let mut shapes = BTreeMap::new();
    let mut spans = Vec::new();
    for _ in 0..tensors {
        let name = h.name()?;
        let rank = h.u32()?;
        if !(1..=4).contains(&rank) {
            return Err("Invalid GGUF tensor rank".into());
        }
        let start = h.0;
        let mut elements = 1u64;
        let mut width = 0;
        for i in 0..rank {
            let d = h.u64()?;
            if i == 0 {
                width = d
            }
            elements = elements
                .checked_mul(d)
                .filter(|n| (1..=268435456).contains(n))
                .ok_or("Invalid GGUF dimensions")?;
        }
        if shapes.insert(name, &start[..start.len() - h.0.len()]).is_some() {
            return Err("Duplicate tensor".into());
        }
        let (block, bytes) = match h.u32()? {
            0 => (1, 4),
            1 | 30 => (1, 2),
            2 => (32, 18),
            3 => (32, 20),
            6 => (32, 22),
            7 => (32, 24),
            8 => (32, 34),
            10 => (256, 84),
            11 => (256, 110),
            12 => (256, 144),
            13 => (256, 176),
            14 => (256, 210),
            _ => return Err("Unsupported GGML tensor encoding".into()),
        };
        let offset = h.u64()?;
        if width % block != 0 || offset % 32 != 0 || offset > size {
            return Err("Invalid tensor alignment".into());
        }
        spans.push((offset, offset + elements / block * bytes));
    }
    if fingerprint(shapes) != shape {
        return Err("Incompatible tensor names or dimensions".into());
    }
    let header = ((data.len() - h.0.len()) as u64).next_multiple_of(32);
    spans.sort_unstable();
    let mut end = 0;
    for (from, to) in spans {
        if from != end {
            return Err("Unexpected tensor overlap or gap".into());
        }
        end = to.next_multiple_of(32)
    }
    if header + end != size {
        return Err("Truncated GGUF or unexpected trailing data".into());
    }
    Ok((slot, quant))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_truncated_and_unbounded() {
        for n in 0..25 {
            assert!(parse(&[0; 25][..n], 25).is_err())
        }
        let mut b = b"GGUF\x03\0\0\0".to_vec();
        for v in [413u64, 1, u64::MAX] {
            b.extend(v.to_le_bytes())
        }
        assert!(parse(&b, 1 << 30).unwrap_err().contains("too long"));
    }
}
