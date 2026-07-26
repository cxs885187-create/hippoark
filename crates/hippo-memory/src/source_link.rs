use uuid::Uuid;

use crate::MemoryError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceSpan {
    source_segment_id: Uuid,
    start_byte: u32,
    end_byte: u32,
}

impl SourceSpan {
    pub fn new(
        source_segment_id: Uuid,
        start_byte: u32,
        end_byte: u32,
    ) -> Result<Self, MemoryError> {
        if source_segment_id.is_nil() || start_byte >= end_byte {
            return Err(MemoryError::InvalidSource);
        }
        Ok(Self {
            source_segment_id,
            start_byte,
            end_byte,
        })
    }

    pub fn source_segment_id(self) -> Uuid {
        self.source_segment_id
    }

    pub fn start_byte(self) -> u32 {
        self.start_byte
    }

    pub fn end_byte(self) -> u32 {
        self.end_byte
    }
}
