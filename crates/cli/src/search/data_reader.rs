pub struct ByteReader {
    pub payload: Vec<u8>,
    pub read_pos: usize,
}

impl ByteReader {
    /// Init byte reader from slice
    pub fn from(bytes: &[u8], size: usize) -> Self {
        Self {
            payload: Vec::from(&bytes[..size]),
            read_pos: 0,
        }
    }

    pub fn validate_start_move(&mut self) -> bool {
        self.read_pos += 3;
        self.payload.starts_with(&[0xAA, 0x55, 0x02])
    }

    /// Reads next u8
    pub fn read_u8(&mut self) -> Option<u8> {
        let p = self.read_pos;
        self.read_pos += 1;
        self.payload.get(p).copied()
    }

    /// Reads next string
    pub fn read_string(&mut self) -> Option<String> {
        let len = self.read_u8()? as usize;

        if self.payload.len() < self.read_pos + len {
            return None;
        }

        let pos: usize = self.read_pos;
        self.read_pos += len;

        Some(String::from_utf8_lossy(&self.payload[pos..pos + len]).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::ByteReader;

    #[test]
    fn decodes_utf8_and_empty_discovery_fields() {
        let datagram = b"\xaa\x55\x02\x05\xc2\xb5SLA\x031.0\x00";
        let mut reader = ByteReader::from(datagram, datagram.len());
        assert!(reader.validate_start_move());
        assert_eq!(reader.read_string().as_deref(), Some("µSLA"));
        assert_eq!(reader.read_string().as_deref(), Some("1.0"));
        assert_eq!(reader.read_string().as_deref(), Some(""));
        assert_eq!(reader.read_string(), None);
    }

    #[test]
    fn rejects_non_response_headers() {
        for datagram in [&b"\xaa\x55\x01"[..], &b"\x00\x55\x02"[..], &b"\xaa\x55"[..]] {
            let mut reader = ByteReader::from(datagram, datagram.len());
            assert!(!reader.validate_start_move());
        }
    }

    #[test]
    fn does_not_read_past_the_received_datagram() {
        let mut reader = ByteReader::from(b"\xaa\x55\x02\x03abc", 6);
        assert!(reader.validate_start_move());
        assert_eq!(reader.read_string(), None);
    }
}
