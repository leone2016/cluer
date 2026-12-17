/// Lee ancho/alto de la cabecera IHDR de un PNG.
pub(crate) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.get(..8)? != SIG || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::dimensions;

    fn header(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b
    }

    #[test]
    fn reads_ihdr() {
        assert_eq!(dimensions(&header(1920, 1080)), Some((1920, 1080)));
    }

    #[test]
    fn rejects_non_png_and_truncated() {
        assert_eq!(dimensions(b"GIF89a"), None);
        assert_eq!(dimensions(&header(1, 1)[..20]), None);
        let mut bad = header(1, 1);
        bad[12] = b'X';
        assert_eq!(dimensions(&bad), None);
    }
}
