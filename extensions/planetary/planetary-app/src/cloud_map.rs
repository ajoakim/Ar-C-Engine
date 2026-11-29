//! Loader for a real cloud cover map (plan 15-04): an 8-bit binary PGM (`P5`), equirectangular,
//! longitude from -180 to 180 left to right and latitude from 90 to -90 top to bottom, 0 clear
//! and 255 overcast. Any cloud composite (for example a public-domain satellite cloud cover
//! image) can be converted to this format with common image tools; the engine reads no image
//! codecs for this.

use engine_sdk::CloudMap;

/// Parse an 8-bit binary PGM from memory.
pub fn parse_pgm(bytes: &[u8]) -> Result<CloudMap, String> {
    let mut pos = 0usize;
    let token = |pos: &mut usize| -> Option<String> {
        loop {
            while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if *pos < bytes.len() && bytes[*pos] == b'#' {
                while *pos < bytes.len() && bytes[*pos] != b'\n' {
                    *pos += 1;
                }
                continue;
            }
            break;
        }
        let start = *pos;
        while *pos < bytes.len() && !bytes[*pos].is_ascii_whitespace() {
            *pos += 1;
        }
        (start < *pos).then(|| String::from_utf8_lossy(&bytes[start..*pos]).into_owned())
    };
    if token(&mut pos).as_deref() != Some("P5") {
        return Err("not a binary PGM (P5)".into());
    }
    let num = |t: Option<String>| t.and_then(|v| v.parse::<u32>().ok());
    let width = num(token(&mut pos)).ok_or("bad width")?;
    let height = num(token(&mut pos)).ok_or("bad height")?;
    let max = num(token(&mut pos)).ok_or("bad maxval")?;
    if max != 255 {
        return Err("only 8-bit PGM (maxval 255) is supported".into());
    }
    // Exactly one whitespace byte separates the header from the data.
    pos += 1;
    let n = width as usize * height as usize;
    let data = bytes
        .get(pos..pos + n)
        .ok_or("pixel data shorter than the header says")?
        .to_vec();
    let map = CloudMap {
        width,
        height,
        data,
    };
    map.validate().map_err(|e| e.to_string())?;
    Ok(map)
}

/// Read and parse a PGM file.
pub fn load_pgm(path: &std::path::Path) -> Result<CloudMap, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_pgm(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_small_pgm_with_a_comment() {
        let mut f = b"P5\n# comment\n16 8\n255\n".to_vec();
        f.extend((0..128u32).map(|i| i as u8));
        let m = parse_pgm(&f).expect("pgm");
        assert_eq!((m.width, m.height, m.data.len()), (16, 8, 128));
        assert_eq!(m.data[5], 5);
    }

    #[test]
    fn rejects_bad_files() {
        assert!(parse_pgm(b"P6\n16 8\n255\n").is_err());
        assert!(parse_pgm(b"P5\n16 8\n255\nshort").is_err());
        assert!(parse_pgm(b"P5\n16 8\n65535\n").is_err());
        assert!(parse_pgm(b"P5\n2 2\n255\nabcd").is_err(), "too small");
    }
}
