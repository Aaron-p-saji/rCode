//! UTF-8 `PieceTreeTextBuffer` with immutable chunks, append-only edit buffer,
//! CRLF/LF preservation, and lossless UTF-16 coordinate translation (ADR-0003).

use crate::{EndOfLine, Position};

const ORIGINAL_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BufferSource {
    Original(usize),
    Add,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    source: BufferSource,
    byte_start: usize,
    byte_len: usize,
    lf_count: usize,
}

/// High-efficiency piece-table text buffer storing UTF-8 natively while exposing
/// exact 0-based UTF-16 `Position` coordinates for VS Code & LSP parity.
#[derive(Debug, Clone)]
pub struct PieceTreeTextBuffer {
    original_chunks: Vec<String>,
    add_buffer: String,
    pieces: Vec<Piece>,
    eol: EndOfLine,
    total_bytes: usize,
    total_lf: usize,
}

impl Default for PieceTreeTextBuffer {
    fn default() -> Self {
        Self::from_str("")
    }
}

impl PieceTreeTextBuffer {
    /// Creates a buffer from an initial string, chunking large inputs on valid UTF-8 & CRLF seams.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(content: &str) -> Self {
        let eol = detect_eol(content);
        let mut original_chunks = Vec::new();
        let mut pieces = Vec::new();
        let mut total_lf = 0usize;

        let mut offset = 0usize;
        while offset < content.len() {
            let mut end = (offset + ORIGINAL_CHUNK_BYTES).min(content.len());
            while end < content.len() && !content.is_char_boundary(end) {
                end -= 1;
            }
            // Never split a `\r\n` sequence across two chunks.
            if end < content.len() && content.as_bytes()[end - 1] == b'\r' && content.as_bytes()[end] == b'\n' {
                end += 1;
            }
            let slice = &content[offset..end];
            let lf_count = count_lf(slice.as_bytes());
            let chunk_idx = original_chunks.len();
            original_chunks.push(slice.to_string());
            pieces.push(Piece {
                source: BufferSource::Original(chunk_idx),
                byte_start: 0,
                byte_len: slice.len(),
                lf_count,
            });
            total_lf += lf_count;
            offset = end;
        }

        Self {
            original_chunks,
            add_buffer: String::new(),
            pieces,
            eol,
            total_bytes: content.len(),
            total_lf,
        }
    }

    pub fn eol(&self) -> EndOfLine {
        self.eol
    }

    pub fn set_eol(&mut self, eol: EndOfLine) {
        self.eol = eol;
    }

    pub fn byte_len(&self) -> usize {
        self.total_bytes
    }

    pub fn line_count(&self) -> u32 {
        (self.total_lf + 1) as u32
    }

    /// Materializes the entire buffer as a UTF-8 `String`.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.total_bytes);
        for piece in &self.pieces {
            out.push_str(self.piece_slice(piece));
        }
        out
    }

    /// Returns the content of 0-based `line` excluding trailing `\r\n` or `\n`.
    pub fn line_content(&self, line: u32) -> Option<String> {
        let (start, end) = self.line_byte_bounds(line)?;
        let mut slice = self.slice_bytes(start, end);
        if slice.ends_with('\n') {
            slice.pop();
            if slice.ends_with('\r') {
                slice.pop();
            }
        }
        Some(slice)
    }

    /// Extracts UTF-8 substring across `[byte_start..byte_end)`.
    pub fn slice_bytes(&self, byte_start: usize, byte_end: usize) -> String {
        let clamped_end = byte_end.min(self.total_bytes);
        let clamped_start = byte_start.min(clamped_end);
        let mut out = String::with_capacity(clamped_end - clamped_start);
        let mut cursor = 0usize;

        for piece in &self.pieces {
            let piece_end = cursor + piece.byte_len;
            if piece_end <= clamped_start {
                cursor = piece_end;
                continue;
            }
            if cursor >= clamped_end {
                break;
            }
            let local_start = clamped_start.saturating_sub(cursor);
            let local_end = (clamped_end - cursor).min(piece.byte_len);
            out.push_str(&self.piece_slice(piece)[local_start..local_end]);
            cursor = piece_end;
        }
        out
    }

    /// Converts a 0-based UTF-16 [`Position`] into an exact UTF-8 byte offset.
    pub fn position_to_byte_offset(&self, pos: Position) -> usize {
        let clamped_line = pos.line.min(self.line_count().saturating_sub(1));
        let Some((line_start, line_end)) = self.line_byte_bounds(clamped_line) else {
            return self.total_bytes;
        };
        let mut line_str = self.slice_bytes(line_start, line_end);
        if line_str.ends_with('\n') {
            line_str.pop();
            if line_str.ends_with('\r') {
                line_str.pop();
            }
        }

        // Fast path for pure ASCII lines (>98% of source code).
        if line_str.is_ascii() {
            return line_start + (pos.character as usize).min(line_str.len());
        }

        let target_u16 = pos.character as usize;
        let mut seen_u16 = 0usize;
        let mut byte_in_line = 0usize;
        for ch in line_str.chars() {
            let u16_len = ch.len_utf16();
            if seen_u16 + u16_len > target_u16 {
                break;
            }
            seen_u16 += u16_len;
            byte_in_line += ch.len_utf8();
            if seen_u16 == target_u16 {
                break;
            }
        }
        line_start + byte_in_line
    }

    /// Converts a UTF-8 byte offset into an exact 0-based UTF-16 [`Position`].
    pub fn byte_offset_to_position(&self, byte_offset: usize) -> Position {
        let target = byte_offset.min(self.total_bytes);
        let mut line = 0u32;
        let mut line_start_byte = 0usize;
        let mut cursor = 0usize;

        for piece in &self.pieces {
            let slice = self.piece_slice(piece);
            if cursor + piece.byte_len <= target {
                if piece.lf_count > 0 {
                    line += piece.lf_count as u32;
                    if let Some(last_nl) = slice.rfind('\n') {
                        line_start_byte = cursor + last_nl + 1;
                    }
                }
                cursor += piece.byte_len;
            } else {
                let prefix = &slice[..(target - cursor)];
                let lfs = count_lf(prefix.as_bytes());
                if lfs > 0 {
                    line += lfs as u32;
                    if let Some(last_nl) = prefix.rfind('\n') {
                        line_start_byte = cursor + last_nl + 1;
                    }
                }
                break;
            }
        }

        let line_prefix = self.slice_bytes(line_start_byte, target);
        let character = if line_prefix.is_ascii() {
            line_prefix.len() as u32
        } else {
            line_prefix.encode_utf16().count() as u32
        };

        Position::new(line, character)
    }

    /// Computes total UTF-16 code units before `byte_offset` (used by VS Code `rangeOffset`).
    pub fn byte_offset_to_utf16_offset(&self, byte_offset: usize) -> usize {
        let clamped = byte_offset.min(self.total_bytes);
        let prefix = self.slice_bytes(0, clamped);
        if prefix.is_ascii() {
            prefix.len()
        } else {
            prefix.encode_utf16().count()
        }
    }

    /// Inserts UTF-8 text at `byte_offset` (must be on a UTF-8 char boundary).
    pub fn insert_bytes(&mut self, byte_offset: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let target = byte_offset.min(self.total_bytes);
        let add_start = self.add_buffer.len();
        self.add_buffer.push_str(text);
        let new_piece = Piece {
            source: BufferSource::Add,
            byte_start: add_start,
            byte_len: text.len(),
            lf_count: count_lf(text.as_bytes()),
        };

        self.total_bytes += new_piece.byte_len;
        self.total_lf += new_piece.lf_count;

        if self.pieces.is_empty() {
            self.pieces.push(new_piece);
            return;
        }

        let mut cursor = 0usize;
        for idx in 0..self.pieces.len() {
            let piece = self.pieces[idx];
            if target == cursor {
                self.pieces.insert(idx, new_piece);
                return;
            }
            if target < cursor + piece.byte_len {
                let split_at = target - cursor;
                let (left, right) = self.split_piece(piece, split_at);
                self.pieces[idx] = left;
                self.pieces.insert(idx + 1, new_piece);
                self.pieces.insert(idx + 2, right);
                return;
            }
            cursor += piece.byte_len;
        }
        self.pieces.push(new_piece);
    }

    /// Deletes `byte_len` bytes starting at `byte_offset`.
    pub fn delete_bytes(&mut self, byte_offset: usize, byte_len: usize) {
        if byte_len == 0 || byte_offset >= self.total_bytes {
            return;
        }
        let del_start = byte_offset;
        let del_end = (byte_offset + byte_len).min(self.total_bytes);

        let mut next_pieces = Vec::with_capacity(self.pieces.len());
        let mut cursor = 0usize;
        let mut new_total_bytes = 0usize;
        let mut new_total_lf = 0usize;

        for piece in self.pieces.clone() {
            let p_start = cursor;
            let p_end = cursor + piece.byte_len;
            cursor = p_end;

            if p_end <= del_start || p_start >= del_end {
                new_total_bytes += piece.byte_len;
                new_total_lf += piece.lf_count;
                next_pieces.push(piece);
                continue;
            }

            if del_start > p_start {
                let left_len = del_start - p_start;
                let (left, _) = self.split_piece(piece, left_len);
                new_total_bytes += left.byte_len;
                new_total_lf += left.lf_count;
                next_pieces.push(left);
            }

            if del_end < p_end {
                let right_offset = del_end - p_start;
                let (_, right) = self.split_piece(piece, right_offset);
                new_total_bytes += right.byte_len;
                new_total_lf += right.lf_count;
                next_pieces.push(right);
            }
        }

        self.pieces = next_pieces;
        self.total_bytes = new_total_bytes;
        self.total_lf = new_total_lf;
    }

    fn line_byte_bounds(&self, target_line: u32) -> Option<(usize, usize)> {
        if target_line >= self.line_count() {
            return None;
        }
        let target_lf = target_line as usize;
        let mut seen_lf = 0usize;
        let mut cursor = 0usize;
        let mut line_start: Option<usize> = if target_lf == 0 { Some(0) } else { None };
        let mut line_end: Option<usize> = None;

        for piece in &self.pieces {
            let slice = self.piece_slice(piece);
            if line_start.is_none() && seen_lf + piece.lf_count < target_lf {
                seen_lf += piece.lf_count;
                cursor += piece.byte_len;
                continue;
            }

            for (rel_idx, byte) in slice.bytes().enumerate() {
                if byte == b'\n' {
                    seen_lf += 1;
                    if line_start.is_none() && seen_lf == target_lf {
                        line_start = Some(cursor + rel_idx + 1);
                    } else if line_start.is_some() && seen_lf == target_lf + 1 {
                        line_end = Some(cursor + rel_idx + 1);
                        break;
                    }
                }
            }
            cursor += piece.byte_len;
            if line_end.is_some() {
                break;
            }
        }

        let start = line_start?;
        let end = line_end.unwrap_or(self.total_bytes);
        Some((start, end))
    }

    fn piece_slice(&self, piece: &Piece) -> &str {
        let base = match piece.source {
            BufferSource::Original(idx) => self.original_chunks[idx].as_str(),
            BufferSource::Add => self.add_buffer.as_str(),
        };
        &base[piece.byte_start..piece.byte_start + piece.byte_len]
    }

    fn split_piece(&self, piece: Piece, split_at: usize) -> (Piece, Piece) {
        let slice = self.piece_slice(&piece);
        let left_lf = count_lf(slice[..split_at].as_bytes());
        let left = Piece {
            source: piece.source,
            byte_start: piece.byte_start,
            byte_len: split_at,
            lf_count: left_lf,
        };
        let right = Piece {
            source: piece.source,
            byte_start: piece.byte_start + split_at,
            byte_len: piece.byte_len - split_at,
            lf_count: piece.lf_count - left_lf,
        };
        (left, right)
    }
}

fn count_lf(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

fn detect_eol(text: &str) -> EndOfLine {
    if text.contains("\r\n") {
        EndOfLine::Crlf
    } else {
        EndOfLine::Lf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_coordinates_handle_emoji_and_crlf() {
        let buf = PieceTreeTextBuffer::from_str("hi 👋\r\nrust🦀");
        assert_eq!(buf.eol(), EndOfLine::Crlf);
        assert_eq!(buf.line_count(), 2);
        assert_eq!(buf.line_content(0).as_deref(), Some("hi 👋"));
        assert_eq!(buf.line_content(1).as_deref(), Some("rust🦀"));

        // "hi " = 3 UTF-16 units; "👋" = 2 UTF-16 units -> end of line 0 is col 5
        let end_line0 = buf.position_to_byte_offset(Position::new(0, 5));
        assert_eq!(end_line0, "hi 👋".len());
        assert_eq!(buf.byte_offset_to_position(end_line0), Position::new(0, 5));

        // Start of line 1
        let start_line1 = buf.position_to_byte_offset(Position::new(1, 0));
        assert_eq!(start_line1, "hi 👋\r\n".len());
        assert_eq!(buf.byte_offset_to_position(start_line1), Position::new(1, 0));
    }

    #[test]
    fn insert_and_delete_across_pieces() {
        let mut buf = PieceTreeTextBuffer::from_str("hello world");
        buf.insert_bytes(5, " rust");
        assert_eq!(buf.text(), "hello rust world");
        buf.delete_bytes(6, 5);
        assert_eq!(buf.text(), "hello world");
    }
}
