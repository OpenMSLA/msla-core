pub struct DataWriter {
    pub payload: Vec<u8>,
}

impl DataWriter {
    pub fn new() -> Self {
        Self {
            payload: Vec::new(),
        }
    }

    /// Writes u8 to the end
    pub fn write_u8(&mut self, x: u8) {
        self.payload.push(x);
    }

    /// Writes string to the end
    pub fn write_string(&mut self, s: impl Into<String>) {
        let str = s.into();

        self.write_u8(str.len() as u8);
        self.payload.extend(str.bytes());
    }

    /// Get writer data as bytes
    pub fn send(&self) -> &[u8] {
        &self.payload
    }
}

#[cfg(test)]
mod tests {
    use super::DataWriter;

    #[test]
    fn writes_discovery_fields_with_utf8_byte_lengths() {
        let mut writer = DataWriter::new();
        writer.payload.extend([0xaa, 0x55, 0x02]);
        writer.write_string("µSLA");
        writer.write_string("1.0");
        writer.write_string("");
        writer.write_u8(2);
        writer.write_string("zip");
        writer.write_string("photon");

        assert_eq!(
            writer.send(),
            b"\xaa\x55\x02\x05\xc2\xb5SLA\x031.0\x00\x02\x03zip\x06photon"
        );
    }
}
