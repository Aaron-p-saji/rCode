//! Arena-indexed Red-Black Balanced `PieceTreeTextBuffer` mirroring
//! `microsoft/vscode/src/vs/editor/common/model/pieceTreeTextBuffer/` (ADR-0003, T020).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]` arena-indexed RB tree (zero `Rc<RefCell<_>>` overhead).
//! - `O(log N)` byte offset, line number, and UTF-16 offset queries via per-node
//!   `size_left`, `lf_left`, and `utf16_left` order statistics.
//! - Consecutive typing coalescing fast-path into the append-only add buffer.
//! - Streaming chunked construction (`PieceTreeBuilder`) preserving UTF-8 and `\r\n` seams.

use crate::{EndOfLine, Position};

const ORIGINAL_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Color {
    Red,
    Black,
}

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
    utf16_len: usize,
}

#[derive(Debug, Clone)]
struct TextChunk {
    text: String,
    /// Byte indices of every `\n` inside `text` for fast intra-chunk line lookup.
    lf_offsets: Vec<usize>,
}

impl TextChunk {
    fn new(text: String) -> Self {
        let lf_offsets = collect_lf_offsets(text.as_bytes());
        Self { text, lf_offsets }
    }

    fn append(&mut self, more: &str) {
        let base = self.text.len();
        for (idx, &b) in more.as_bytes().iter().enumerate() {
            if b == b'\n' {
                self.lf_offsets.push(base + idx);
            }
        }
        self.text.push_str(more);
    }

    /// Returns byte offsets of `\n` inside `[byte_start .. byte_start + byte_len)` using binary search.
    fn nth_lf_in_slice(&self, byte_start: usize, byte_len: usize, n: usize) -> Option<usize> {
        let first = self.lf_offsets.partition_point(|&off| off < byte_start);
        let idx = first.checked_add(n)?;
        let off = *self.lf_offsets.get(idx)?;
        if off < byte_start + byte_len {
            Some(off)
        } else {
            None
        }
    }

    fn count_lf_in_range(&self, start: usize, end: usize) -> usize {
        let lo = self.lf_offsets.partition_point(|&off| off < start);
        let hi = self.lf_offsets.partition_point(|&off| off < end);
        hi.saturating_sub(lo)
    }
}

#[derive(Debug, Clone)]
struct RbNode {
    color: Color,
    parent: Option<usize>,
    left: Option<usize>,
    right: Option<usize>,
    piece: Piece,
    /// Total UTF-8 bytes in the left subtree.
    size_left: usize,
    /// Total `\n` characters in the left subtree.
    lf_left: usize,
    /// Total UTF-16 code units in the left subtree.
    utf16_left: usize,
}

/// Streaming builder for constructing a [`PieceTreeTextBuffer`] from arbitrarily sized chunks
/// without ever splitting `\r\n` sequences across chunk boundaries.
#[derive(Debug, Default)]
pub struct PieceTreeBuilder {
    chunks: Vec<TextChunk>,
    pending_cr: bool,
    saw_crlf: bool,
}

impl PieceTreeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accepts the next UTF-8 chunk of a file stream.
    pub fn accept_chunk(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        let mut owned = String::with_capacity(chunk.len() + usize::from(self.pending_cr));
        if self.pending_cr {
            owned.push('\r');
            self.pending_cr = false;
        }
        owned.push_str(chunk);

        if owned.ends_with('\r') {
            owned.pop();
            self.pending_cr = true;
        }

        if owned.contains("\r\n") {
            self.saw_crlf = true;
        }

        self.push_split_chunks(&owned);
    }

    /// Finalizes the stream into a balanced [`PieceTreeTextBuffer`].
    pub fn finish(mut self) -> PieceTreeTextBuffer {
        if self.pending_cr {
            self.push_split_chunks("\r");
            self.pending_cr = false;
        }
        let eol = if self.saw_crlf {
            EndOfLine::Crlf
        } else {
            EndOfLine::Lf
        };
        PieceTreeTextBuffer::from_chunks(self.chunks, eol)
    }

    fn push_split_chunks(&mut self, content: &str) {
        let mut offset = 0usize;
        while offset < content.len() {
            let mut end = (offset + ORIGINAL_CHUNK_BYTES).min(content.len());
            while end < content.len() && !content.is_char_boundary(end) {
                end -= 1;
            }
            if end < content.len()
                && end > offset
                && content.as_bytes()[end - 1] == b'\r'
                && content.as_bytes()[end] == b'\n'
            {
                end += 1;
            }
            let slice = &content[offset..end];
            if !slice.is_empty() {
                self.chunks.push(TextChunk::new(slice.to_string()));
            }
            offset = end;
        }
    }
}

/// Arena-indexed Red-Black Balanced PieceTree text buffer.
#[derive(Debug, Clone)]
pub struct PieceTreeTextBuffer {
    original_chunks: Vec<TextChunk>,
    add_chunk: TextChunk,
    nodes: Vec<RbNode>,
    free_list: Vec<usize>,
    root: Option<usize>,
    eol: EndOfLine,
    total_bytes: usize,
    total_lf: usize,
    total_utf16: usize,
    /// Tracks the last inserted node + add_buffer offset for O(log N) typing coalescing.
    last_change_node: Option<(usize, usize)>,
}

impl Default for PieceTreeTextBuffer {
    fn default() -> Self {
        Self::from_str("")
    }
}

impl PieceTreeTextBuffer {
    /// Creates a balanced buffer from an initial UTF-8 string.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(content: &str) -> Self {
        let mut builder = PieceTreeBuilder::new();
        builder.accept_chunk(content);
        builder.finish()
    }

    fn from_chunks(original_chunks: Vec<TextChunk>, eol: EndOfLine) -> Self {
        let mut tree = Self {
            original_chunks,
            add_chunk: TextChunk::new(String::new()),
            nodes: Vec::new(),
            free_list: Vec::new(),
            root: None,
            eol,
            total_bytes: 0,
            total_lf: 0,
            total_utf16: 0,
            last_change_node: None,
        };

        let mut last_node: Option<usize> = None;
        for chunk_idx in 0..tree.original_chunks.len() {
            let chunk = &tree.original_chunks[chunk_idx];
            if chunk.text.is_empty() {
                continue;
            }
            let piece = Piece {
                source: BufferSource::Original(chunk_idx),
                byte_start: 0,
                byte_len: chunk.text.len(),
                lf_count: chunk.lf_offsets.len(),
                utf16_len: utf16_len_of(&chunk.text),
            };
            tree.total_bytes += piece.byte_len;
            tree.total_lf += piece.lf_count;
            tree.total_utf16 += piece.utf16_len;

            last_node = Some(match last_node {
                None => tree.insert_root(piece),
                Some(prev) => tree.insert_after(prev, piece),
            });
        }
        tree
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

    pub fn utf16_len(&self) -> usize {
        self.total_utf16
    }

    pub fn line_count(&self) -> u32 {
        (self.total_lf + 1) as u32
    }

    /// Materializes the full buffer as a UTF-8 `String` via in-order traversal.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.total_bytes);
        let mut curr = self.root.map(|r| self.leftmost(r));
        while let Some(idx) = curr {
            out.push_str(self.piece_slice(&self.nodes[idx].piece));
            curr = self.next_in_order(idx);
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

    /// Extracts UTF-8 substring across `[byte_start..byte_end)` in `O(log N + output_len)`.
    pub fn slice_bytes(&self, byte_start: usize, byte_end: usize) -> String {
        let clamped_end = byte_end.min(self.total_bytes);
        let clamped_start = byte_start.min(clamped_end);
        if clamped_start == clamped_end {
            return String::new();
        }
        let mut out = String::with_capacity(clamped_end - clamped_start);
        let Some((mut curr, mut offset_in_node)) = self.find_node_at_byte(clamped_start) else {
            return out;
        };

        let mut remaining = clamped_end - clamped_start;
        while remaining > 0 {
            let piece = self.nodes[curr].piece;
            let available = piece.byte_len - offset_in_node;
            let take = remaining.min(available);
            let slice = self.piece_slice(&piece);
            out.push_str(&slice[offset_in_node..offset_in_node + take]);
            remaining -= take;
            offset_in_node = 0;
            if remaining == 0 {
                break;
            }
            match self.next_in_order(curr) {
                Some(next) => curr = next,
                None => break,
            }
        }
        out
    }

    /// Converts a 0-based UTF-16 [`Position`] into an exact UTF-8 byte offset in `O(log N + col)`.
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

    /// Converts a UTF-8 byte offset into an exact 0-based UTF-16 [`Position`] in `O(log N + col)`.
    pub fn byte_offset_to_position(&self, byte_offset: usize) -> Position {
        let target = byte_offset.min(self.total_bytes);
        if target == 0 || self.root.is_none() {
            return Position::new(0, 0);
        }

        let line = self.lf_count_before_byte(target) as u32;
        let line_start = self.line_start_byte(line).unwrap_or(0);
        let prefix = self.slice_bytes(line_start, target);
        let character = utf16_len_of(&prefix) as u32;
        Position::new(line, character)
    }

    /// Computes total UTF-16 code units before `byte_offset` in `O(log N + intra_piece_offset)`.
    pub fn byte_offset_to_utf16_offset(&self, byte_offset: usize) -> usize {
        let target = byte_offset.min(self.total_bytes);
        if target == 0 {
            return 0;
        }
        if target == self.total_bytes {
            return self.total_utf16;
        }
        let mut curr = self.root;
        let mut remaining_bytes = target;
        let mut acc_utf16 = 0usize;

        while let Some(idx) = curr {
            let node = &self.nodes[idx];
            if remaining_bytes < node.size_left {
                curr = node.left;
            } else {
                remaining_bytes -= node.size_left;
                acc_utf16 += node.utf16_left;
                if remaining_bytes <= node.piece.byte_len {
                    if remaining_bytes == node.piece.byte_len {
                        acc_utf16 += node.piece.utf16_len;
                    } else {
                        let prefix = &self.piece_slice(&node.piece)[..remaining_bytes];
                        acc_utf16 += utf16_len_of(prefix);
                    }
                    return acc_utf16;
                }
                remaining_bytes -= node.piece.byte_len;
                acc_utf16 += node.piece.utf16_len;
                curr = node.right;
            }
        }
        acc_utf16
    }

    /// Inserts UTF-8 `text` at `byte_offset` in `O(log N)` with sequential typing coalescing.
    pub fn insert_bytes(&mut self, byte_offset: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let target = byte_offset.min(self.total_bytes);
        let add_start = self.add_chunk.text.len();
        self.add_chunk.append(text);
        let added_bytes = text.len();
        let added_lf = self
            .add_chunk
            .count_lf_in_range(add_start, add_start + added_bytes);
        let added_utf16 = utf16_len_of(text);

        self.total_bytes += added_bytes;
        self.total_lf += added_lf;
        self.total_utf16 += added_utf16;

        // Fast-path coalescing: extending the immediately preceding add-buffer piece in place.
        if let Some((last_idx, expected_offset)) = self.last_change_node {
            if target == expected_offset && last_idx < self.nodes.len() {
                let p = self.nodes[last_idx].piece;
                if p.source == BufferSource::Add && p.byte_start + p.byte_len == add_start {
                    self.nodes[last_idx].piece.byte_len += added_bytes;
                    self.nodes[last_idx].piece.lf_count += added_lf;
                    self.nodes[last_idx].piece.utf16_len += added_utf16;
                    self.update_tree_metadata(
                        last_idx,
                        added_bytes as isize,
                        added_lf as isize,
                        added_utf16 as isize,
                    );
                    self.last_change_node = Some((last_idx, target + added_bytes));
                    return;
                }
            }
        }

        let new_piece = Piece {
            source: BufferSource::Add,
            byte_start: add_start,
            byte_len: added_bytes,
            lf_count: added_lf,
            utf16_len: added_utf16,
        };

        let Some(root_idx) = self.root else {
            let root_idx = self.insert_root(new_piece);
            self.last_change_node = Some((root_idx, target + added_bytes));
            return;
        };

        if target == self.total_bytes - added_bytes {
            // Appending at the very end of the document.
            let right_idx = self.rightmost(root_idx);
            let inserted = self.insert_after(right_idx, new_piece);
            self.last_change_node = Some((inserted, target + added_bytes));
            return;
        }

        let Some((node_idx, offset_in_node)) = self.find_node_at_byte(target) else {
            let right_idx = self.rightmost(root_idx);
            let inserted = self.insert_after(right_idx, new_piece);
            self.last_change_node = Some((inserted, target + added_bytes));
            return;
        };

        let inserted = if offset_in_node == 0 {
            self.insert_before(node_idx, new_piece)
        } else if offset_in_node == self.nodes[node_idx].piece.byte_len {
            self.insert_after(node_idx, new_piece)
        } else {
            // Split `node_idx` into [left, new_piece, right].
            let orig = self.nodes[node_idx].piece;
            let (left_piece, right_piece) = self.split_piece(orig, offset_in_node);
            let delta_bytes = left_piece.byte_len as isize - orig.byte_len as isize;
            let delta_lf = left_piece.lf_count as isize - orig.lf_count as isize;
            let delta_utf16 = left_piece.utf16_len as isize - orig.utf16_len as isize;
            self.nodes[node_idx].piece = left_piece;
            self.update_tree_metadata(node_idx, delta_bytes, delta_lf, delta_utf16);

            let mid = self.insert_after(node_idx, new_piece);
            let _ = self.insert_after(mid, right_piece);
            mid
        };

        self.last_change_node = Some((inserted, target + added_bytes));
    }

    /// Deletes `byte_len` bytes starting at `byte_offset` in `O(log N + deleted_pieces)`.
    pub fn delete_bytes(&mut self, byte_offset: usize, byte_len: usize) {
        self.last_change_node = None;
        if byte_len == 0 || byte_offset >= self.total_bytes || self.root.is_none() {
            return;
        }
        let del_start = byte_offset;
        let del_end = (byte_offset + byte_len).min(self.total_bytes);
        let mut remaining = del_end - del_start;

        let Some((mut curr, mut offset_in_node)) = self.find_node_at_byte(del_start) else {
            return;
        };

        let mut to_delete_nodes = Vec::new();
        while remaining > 0 {
            let orig = self.nodes[curr].piece;
            let avail = orig.byte_len - offset_in_node;
            let next_node = self.next_in_order(curr);

            if offset_in_node == 0 && remaining >= orig.byte_len {
                // Entire piece falls inside the deleted range.
                self.total_bytes -= orig.byte_len;
                self.total_lf -= orig.lf_count;
                self.total_utf16 -= orig.utf16_len;
                remaining -= orig.byte_len;
                to_delete_nodes.push(curr);
            } else if offset_in_node == 0 {
                // Trim prefix of `curr`.
                let (removed, kept) = self.split_piece(orig, remaining);
                self.total_bytes -= removed.byte_len;
                self.total_lf -= removed.lf_count;
                self.total_utf16 -= removed.utf16_len;
                self.nodes[curr].piece = kept;
                self.update_tree_metadata(
                    curr,
                    -(removed.byte_len as isize),
                    -(removed.lf_count as isize),
                    -(removed.utf16_len as isize),
                );
                remaining = 0;
            } else if remaining >= avail {
                // Trim suffix of `curr`.
                let (kept, removed) = self.split_piece(orig, offset_in_node);
                self.total_bytes -= removed.byte_len;
                self.total_lf -= removed.lf_count;
                self.total_utf16 -= removed.utf16_len;
                self.nodes[curr].piece = kept;
                self.update_tree_metadata(
                    curr,
                    -(removed.byte_len as isize),
                    -(removed.lf_count as isize),
                    -(removed.utf16_len as isize),
                );
                remaining -= avail;
            } else {
                // Delete strictly inside the middle of `curr` -> split into left + right.
                let (left_piece, rest) = self.split_piece(orig, offset_in_node);
                let (removed, right_piece) = self.split_piece(rest, remaining);
                self.total_bytes -= removed.byte_len;
                self.total_lf -= removed.lf_count;
                self.total_utf16 -= removed.utf16_len;

                self.nodes[curr].piece = left_piece;
                let shrink_bytes = orig.byte_len - left_piece.byte_len;
                let shrink_lf = orig.lf_count - left_piece.lf_count;
                let shrink_utf16 = orig.utf16_len - left_piece.utf16_len;
                self.update_tree_metadata(
                    curr,
                    -(shrink_bytes as isize),
                    -(shrink_lf as isize),
                    -(shrink_utf16 as isize),
                );
                let _ = self.insert_after(curr, right_piece);
                remaining = 0;
            }

            offset_in_node = 0;
            if remaining == 0 {
                break;
            }
            match next_node {
                Some(n) => curr = n,
                None => break,
            }
        }

        // Delete collected whole nodes in reverse order? Any order works cleanly when looked up by index,
        // EXCEPT copying successor's piece into `z` during RB-delete mutates `z` and frees `y`!
        // Therefore delete one by one by re-locating `del_start` or deleting strictly from largest-to-smallest?
        // Even cleaner: if we mark whole-removed pieces as 0-length during the sweep above and delete by
        // finding any 0-length nodes, wait — why not just delete each whole node safely by re-querying?
        // Wait: if we delete `to_delete_nodes` in REVERSE in-order (right-to-left), the successor of `z`
        // is ALWAYS strictly to the right of `z` and has ALREADY been processed, so `y` can NEVER be
        // an unprocessed node in `to_delete_nodes`! Let's verify that:
        // Suppose `to_delete_nodes = [A, B, C]` in ascending in-order.
        // We pop `C` first: its successor `y` (if 2 children) is strictly > `C`, so `y` is NOT in `{A, B}`!
        // Then we pop `B`: its successor `y` is strictly > `B` (cannot be `A`, and `C` was already freed!).
        // Then we pop `A`: its successor `y` is strictly > `A` (neither `B` nor `C` exist!).
        // Therefore popping `to_delete_nodes` in reverse order is 100% alias-free!
        while let Some(node_idx) = to_delete_nodes.pop() {
            self.delete_node(node_idx);
        }
    }

    // --- Line & byte order-statistic queries (O(log N)) ---

    fn line_byte_bounds(&self, target_line: u32) -> Option<(usize, usize)> {
        if target_line >= self.line_count() {
            return None;
        }
        let start = self.line_start_byte(target_line)?;
        let end = if target_line + 1 < self.line_count() {
            self.line_start_byte(target_line + 1)?
        } else {
            self.total_bytes
        };
        Some((start, end))
    }

    fn line_start_byte(&self, target_line: u32) -> Option<usize> {
        if target_line == 0 {
            return Some(0);
        }
        let target_lf_idx = (target_line - 1) as usize; // 0-based index of the `\n` ending previous line
        if target_lf_idx >= self.total_lf {
            return None;
        }

        let mut curr = self.root;
        let mut remaining_lf = target_lf_idx;
        let mut acc_bytes = 0usize;

        while let Some(idx) = curr {
            let node = &self.nodes[idx];
            if remaining_lf < node.lf_left {
                curr = node.left;
            } else {
                remaining_lf -= node.lf_left;
                acc_bytes += node.size_left;
                if remaining_lf < node.piece.lf_count {
                    let chunk = self.chunk_for(node.piece.source);
                    let lf_pos = chunk.nth_lf_in_slice(
                        node.piece.byte_start,
                        node.piece.byte_len,
                        remaining_lf,
                    )?;
                    let rel = lf_pos - node.piece.byte_start;
                    return Some(acc_bytes + rel + 1);
                }
                remaining_lf -= node.piece.lf_count;
                acc_bytes += node.piece.byte_len;
                curr = node.right;
            }
        }
        None
    }

    fn lf_count_before_byte(&self, byte_offset: usize) -> usize {
        let mut curr = self.root;
        let mut remaining = byte_offset.min(self.total_bytes);
        let mut acc_lf = 0usize;

        while let Some(idx) = curr {
            let node = &self.nodes[idx];
            if remaining < node.size_left {
                curr = node.left;
            } else {
                remaining -= node.size_left;
                acc_lf += node.lf_left;
                if remaining <= node.piece.byte_len {
                    let chunk = self.chunk_for(node.piece.source);
                    acc_lf += chunk.count_lf_in_range(
                        node.piece.byte_start,
                        node.piece.byte_start + remaining,
                    );
                    return acc_lf;
                }
                remaining -= node.piece.byte_len;
                acc_lf += node.piece.lf_count;
                curr = node.right;
            }
        }
        acc_lf
    }

    /// Finds `(node_idx, offset_in_node)` containing `byte_offset` (`offset_in_node < piece.byte_len`).
    fn find_node_at_byte(&self, byte_offset: usize) -> Option<(usize, usize)> {
        let mut curr = self.root;
        let mut remaining = byte_offset;

        while let Some(idx) = curr {
            let node = &self.nodes[idx];
            if remaining < node.size_left {
                curr = node.left;
            } else {
                remaining -= node.size_left;
                if remaining < node.piece.byte_len {
                    return Some((idx, remaining));
                }
                remaining -= node.piece.byte_len;
                curr = node.right;
            }
        }
        None
    }

    // --- Chunk & Piece helpers ---

    fn chunk_for(&self, source: BufferSource) -> &TextChunk {
        match source {
            BufferSource::Original(idx) => &self.original_chunks[idx],
            BufferSource::Add => &self.add_chunk,
        }
    }

    fn piece_slice(&self, piece: &Piece) -> &str {
        let chunk = self.chunk_for(piece.source);
        &chunk.text[piece.byte_start..piece.byte_start + piece.byte_len]
    }

    fn split_piece(&self, piece: Piece, split_at: usize) -> (Piece, Piece) {
        let chunk = self.chunk_for(piece.source);
        let left_end = piece.byte_start + split_at;
        let left_lf = chunk.count_lf_in_range(piece.byte_start, left_end);
        let left_utf16 = utf16_len_of(&chunk.text[piece.byte_start..left_end]);

        let left = Piece {
            source: piece.source,
            byte_start: piece.byte_start,
            byte_len: split_at,
            lf_count: left_lf,
            utf16_len: left_utf16,
        };
        let right = Piece {
            source: piece.source,
            byte_start: left_end,
            byte_len: piece.byte_len - split_at,
            lf_count: piece.lf_count - left_lf,
            utf16_len: piece.utf16_len - left_utf16,
        };
        (left, right)
    }

    // --- Arena-indexed Red-Black Tree primitives ---

    fn alloc_node(&mut self, piece: Piece, color: Color) -> usize {
        let node = RbNode {
            color,
            parent: None,
            left: None,
            right: None,
            piece,
            size_left: 0,
            lf_left: 0,
            utf16_left: 0,
        };
        if let Some(slot) = self.free_list.pop() {
            self.nodes[slot] = node;
            slot
        } else {
            let idx = self.nodes.len();
            self.nodes.push(node);
            idx
        }
    }

    fn insert_root(&mut self, piece: Piece) -> usize {
        let idx = self.alloc_node(piece, Color::Black);
        self.root = Some(idx);
        idx
    }

    fn insert_after(&mut self, anchor: usize, piece: Piece) -> usize {
        let z = self.alloc_node(piece, Color::Red);
        if let Some(right) = self.nodes[anchor].right {
            let succ = self.leftmost(right);
            self.nodes[succ].left = Some(z);
            self.nodes[z].parent = Some(succ);
        } else {
            self.nodes[anchor].right = Some(z);
            self.nodes[z].parent = Some(anchor);
        }
        self.update_tree_metadata(
            z,
            piece.byte_len as isize,
            piece.lf_count as isize,
            piece.utf16_len as isize,
        );
        self.insert_fixup(z);
        z
    }

    fn insert_before(&mut self, anchor: usize, piece: Piece) -> usize {
        let z = self.alloc_node(piece, Color::Red);
        if let Some(left) = self.nodes[anchor].left {
            let pred = self.rightmost(left);
            self.nodes[pred].right = Some(z);
            self.nodes[z].parent = Some(pred);
        } else {
            self.nodes[anchor].left = Some(z);
            self.nodes[z].parent = Some(anchor);
        }
        self.update_tree_metadata(
            z,
            piece.byte_len as isize,
            piece.lf_count as isize,
            piece.utf16_len as isize,
        );
        self.insert_fixup(z);
        z
    }

    fn update_tree_metadata(
        &mut self,
        mut curr: usize,
        delta_bytes: isize,
        delta_lf: isize,
        delta_utf16: isize,
    ) {
        if delta_bytes == 0 && delta_lf == 0 && delta_utf16 == 0 {
            return;
        }
        while let Some(p) = self.nodes[curr].parent {
            if self.nodes[p].left == Some(curr) {
                self.nodes[p].size_left = (self.nodes[p].size_left as isize + delta_bytes) as usize;
                self.nodes[p].lf_left = (self.nodes[p].lf_left as isize + delta_lf) as usize;
                self.nodes[p].utf16_left =
                    (self.nodes[p].utf16_left as isize + delta_utf16) as usize;
            }
            curr = p;
        }
    }

    fn left_rotate(&mut self, x: usize) {
        let Some(y) = self.nodes[x].right else {
            return;
        };
        // Update y's left subtree order statistics before relinking.
        self.nodes[y].size_left += self.nodes[x].size_left + self.nodes[x].piece.byte_len;
        self.nodes[y].lf_left += self.nodes[x].lf_left + self.nodes[x].piece.lf_count;
        self.nodes[y].utf16_left += self.nodes[x].utf16_left + self.nodes[x].piece.utf16_len;

        let y_left = self.nodes[y].left;
        self.nodes[x].right = y_left;
        if let Some(b) = y_left {
            self.nodes[b].parent = Some(x);
        }

        let x_parent = self.nodes[x].parent;
        self.nodes[y].parent = x_parent;
        match x_parent {
            None => self.root = Some(y),
            Some(p) if self.nodes[p].left == Some(x) => self.nodes[p].left = Some(y),
            Some(p) => self.nodes[p].right = Some(y),
        }

        self.nodes[y].left = Some(x);
        self.nodes[x].parent = Some(y);
    }

    fn right_rotate(&mut self, y: usize) {
        let Some(x) = self.nodes[y].left else {
            return;
        };
        // Update y's left subtree order statistics before relinking.
        self.nodes[y].size_left -= self.nodes[x].size_left + self.nodes[x].piece.byte_len;
        self.nodes[y].lf_left -= self.nodes[x].lf_left + self.nodes[x].piece.lf_count;
        self.nodes[y].utf16_left -= self.nodes[x].utf16_left + self.nodes[x].piece.utf16_len;

        let x_right = self.nodes[x].right;
        self.nodes[y].left = x_right;
        if let Some(b) = x_right {
            self.nodes[b].parent = Some(y);
        }

        let y_parent = self.nodes[y].parent;
        self.nodes[x].parent = y_parent;
        match y_parent {
            None => self.root = Some(x),
            Some(p) if self.nodes[p].left == Some(y) => self.nodes[p].left = Some(x),
            Some(p) => self.nodes[p].right = Some(x),
        }

        self.nodes[x].right = Some(y);
        self.nodes[y].parent = Some(x);
    }

    fn insert_fixup(&mut self, mut z: usize) {
        while let Some(p) = self.nodes[z].parent {
            if self.nodes[p].color == Color::Black {
                break;
            }
            let Some(g) = self.nodes[p].parent else {
                break;
            };
            if self.nodes[g].left == Some(p) {
                let uncle = self.nodes[g].right;
                if self.is_red(uncle) {
                    self.nodes[p].color = Color::Black;
                    if let Some(u) = uncle {
                        self.nodes[u].color = Color::Black;
                    }
                    self.nodes[g].color = Color::Red;
                    z = g;
                } else {
                    if self.nodes[p].right == Some(z) {
                        z = p;
                        self.left_rotate(z);
                    }
                    if let Some(np) = self.nodes[z].parent {
                        self.nodes[np].color = Color::Black;
                        if let Some(ng) = self.nodes[np].parent {
                            self.nodes[ng].color = Color::Red;
                            self.right_rotate(ng);
                        }
                    }
                }
            } else {
                let uncle = self.nodes[g].left;
                if self.is_red(uncle) {
                    self.nodes[p].color = Color::Black;
                    if let Some(u) = uncle {
                        self.nodes[u].color = Color::Black;
                    }
                    self.nodes[g].color = Color::Red;
                    z = g;
                } else {
                    if self.nodes[p].left == Some(z) {
                        z = p;
                        self.right_rotate(z);
                    }
                    if let Some(np) = self.nodes[z].parent {
                        self.nodes[np].color = Color::Black;
                        if let Some(ng) = self.nodes[np].parent {
                            self.nodes[ng].color = Color::Red;
                            self.left_rotate(ng);
                        }
                    }
                }
            }
        }
        if let Some(r) = self.root {
            self.nodes[r].color = Color::Black;
        }
    }

    fn delete_node(&mut self, z: usize) {
        let y = match (self.nodes[z].left, self.nodes[z].right) {
            (Some(_), Some(right)) => self.leftmost(right),
            _ => z,
        };

        let y_piece = self.nodes[y].piece;
        let y_original_color = self.nodes[y].color;

        // Remove y's contribution from all ancestors where y is in their left subtree.
        self.update_tree_metadata(
            y,
            -(y_piece.byte_len as isize),
            -(y_piece.lf_count as isize),
            -(y_piece.utf16_len as isize),
        );

        let x = self.nodes[y].left.or(self.nodes[y].right);
        let x_parent = self.nodes[y].parent;

        if let Some(xn) = x {
            self.nodes[xn].parent = x_parent;
        }
        match x_parent {
            None => self.root = x,
            Some(p) if self.nodes[p].left == Some(y) => self.nodes[p].left = x,
            Some(p) => self.nodes[p].right = x,
        }

        if y != z {
            let z_old = self.nodes[z].piece;
            self.nodes[z].piece = y_piece;
            self.update_tree_metadata(
                z,
                y_piece.byte_len as isize - z_old.byte_len as isize,
                y_piece.lf_count as isize - z_old.lf_count as isize,
                y_piece.utf16_len as isize - z_old.utf16_len as isize,
            );
        }

        self.free_list.push(y);

        if y_original_color == Color::Black {
            self.delete_fixup(x, x_parent);
        }
    }

    fn delete_fixup(&mut self, mut x: Option<usize>, mut x_parent: Option<usize>) {
        while x != self.root && self.is_black(x) {
            let Some(p) = x_parent else {
                break;
            };
            if self.nodes[p].left == x {
                let Some(mut w) = self.nodes[p].right else {
                    break;
                };
                if self.is_red(Some(w)) {
                    self.nodes[w].color = Color::Black;
                    self.nodes[p].color = Color::Red;
                    self.left_rotate(p);
                    let Some(nw) = self.nodes[p].right else {
                        break;
                    };
                    w = nw;
                }
                if self.is_black(self.nodes[w].left) && self.is_black(self.nodes[w].right) {
                    self.nodes[w].color = Color::Red;
                    x = Some(p);
                    x_parent = self.nodes[p].parent;
                } else {
                    if self.is_black(self.nodes[w].right) {
                        if let Some(wl) = self.nodes[w].left {
                            self.nodes[wl].color = Color::Black;
                        }
                        self.nodes[w].color = Color::Red;
                        self.right_rotate(w);
                        if let Some(nw) = self.nodes[p].right {
                            w = nw;
                        }
                    }
                    self.nodes[w].color = self.nodes[p].color;
                    self.nodes[p].color = Color::Black;
                    if let Some(wr) = self.nodes[w].right {
                        self.nodes[wr].color = Color::Black;
                    }
                    self.left_rotate(p);
                    x = self.root;
                    x_parent = None;
                }
            } else {
                let Some(mut w) = self.nodes[p].left else {
                    break;
                };
                if self.is_red(Some(w)) {
                    self.nodes[w].color = Color::Black;
                    self.nodes[p].color = Color::Red;
                    self.right_rotate(p);
                    let Some(nw) = self.nodes[p].left else {
                        break;
                    };
                    w = nw;
                }
                if self.is_black(self.nodes[w].right) && self.is_black(self.nodes[w].left) {
                    self.nodes[w].color = Color::Red;
                    x = Some(p);
                    x_parent = self.nodes[p].parent;
                } else {
                    if self.is_black(self.nodes[w].left) {
                        if let Some(wr) = self.nodes[w].right {
                            self.nodes[wr].color = Color::Black;
                        }
                        self.nodes[w].color = Color::Red;
                        self.left_rotate(w);
                        if let Some(nw) = self.nodes[p].left {
                            w = nw;
                        }
                    }
                    self.nodes[w].color = self.nodes[p].color;
                    self.nodes[p].color = Color::Black;
                    if let Some(wl) = self.nodes[w].left {
                        self.nodes[wl].color = Color::Black;
                    }
                    self.right_rotate(p);
                    x = self.root;
                    x_parent = None;
                }
            }
        }
        if let Some(xn) = x {
            self.nodes[xn].color = Color::Black;
        }
    }

    fn is_red(&self, idx: Option<usize>) -> bool {
        idx.map(|i| self.nodes[i].color == Color::Red)
            .unwrap_or(false)
    }

    fn is_black(&self, idx: Option<usize>) -> bool {
        !self.is_red(idx)
    }

    fn leftmost(&self, mut idx: usize) -> usize {
        while let Some(l) = self.nodes[idx].left {
            idx = l;
        }
        idx
    }

    fn rightmost(&self, mut idx: usize) -> usize {
        while let Some(r) = self.nodes[idx].right {
            idx = r;
        }
        idx
    }

    fn next_in_order(&self, mut idx: usize) -> Option<usize> {
        if let Some(r) = self.nodes[idx].right {
            return Some(self.leftmost(r));
        }
        while let Some(p) = self.nodes[idx].parent {
            if self.nodes[p].left == Some(idx) {
                return Some(p);
            }
            idx = p;
        }
        None
    }
}

fn collect_lf_offsets(bytes: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            out.push(idx);
        }
    }
    out
}

fn utf16_len_of(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_rb_invariants(buf: &PieceTreeTextBuffer) {
        let Some(root) = buf.root else {
            assert_eq!(buf.total_bytes, 0);
            assert_eq!(buf.total_lf, 0);
            assert_eq!(buf.total_utf16, 0);
            return;
        };
        assert_eq!(buf.nodes[root].color, Color::Black, "root must be black");
        assert!(buf.nodes[root].parent.is_none(), "root parent must be None");

        fn check(
            buf: &PieceTreeTextBuffer,
            idx: Option<usize>,
            expected_parent: Option<usize>,
        ) -> (usize, usize, usize, usize) {
            let Some(i) = idx else {
                return (1, 0, 0, 0); // nil leaves contribute 1 black height
            };
            let n = &buf.nodes[i];
            assert_eq!(n.parent, expected_parent, "broken parent pointer at {i}");
            if n.color == Color::Red {
                assert!(buf.is_black(n.left), "red node {i} has red left child");
                assert!(buf.is_black(n.right), "red node {i} has red right child");
            }
            let (lbh, lbytes, llf, lu16) = check(buf, n.left, Some(i));
            let (rbh, rbytes, rlf, ru16) = check(buf, n.right, Some(i));
            assert_eq!(lbh, rbh, "black height mismatch at node {i}");
            assert_eq!(n.size_left, lbytes, "size_left drift at node {i}");
            assert_eq!(n.lf_left, llf, "lf_left drift at node {i}");
            assert_eq!(n.utf16_left, lu16, "utf16_left drift at node {i}");

            let bh = lbh + usize::from(n.color == Color::Black);
            (
                bh,
                lbytes + n.piece.byte_len + rbytes,
                llf + n.piece.lf_count + rlf,
                lu16 + n.piece.utf16_len + ru16,
            )
        }

        let (_, total_b, total_lf, total_u16) = check(buf, Some(root), None);
        assert_eq!(total_b, buf.total_bytes);
        assert_eq!(total_lf, buf.total_lf);
        assert_eq!(total_u16, buf.total_utf16);
    }

    #[test]
    fn utf16_coordinates_handle_emoji_and_crlf() {
        let buf = PieceTreeTextBuffer::from_str("hi 👋\r\nrust🦀");
        verify_rb_invariants(&buf);
        assert_eq!(buf.eol(), EndOfLine::Crlf);
        assert_eq!(buf.line_count(), 2);
        assert_eq!(buf.line_content(0).as_deref(), Some("hi 👋"));
        assert_eq!(buf.line_content(1).as_deref(), Some("rust🦀"));

        let end_line0 = buf.position_to_byte_offset(Position::new(0, 5));
        assert_eq!(end_line0, "hi 👋".len());
        assert_eq!(buf.byte_offset_to_position(end_line0), Position::new(0, 5));
        assert_eq!(buf.byte_offset_to_utf16_offset(end_line0), 5);

        let start_line1 = buf.position_to_byte_offset(Position::new(1, 0));
        assert_eq!(start_line1, "hi 👋\r\n".len());
        assert_eq!(
            buf.byte_offset_to_position(start_line1),
            Position::new(1, 0)
        );
        assert_eq!(buf.byte_offset_to_utf16_offset(start_line1), 7);
    }

    #[test]
    fn streaming_builder_preserves_split_crlf_seams() {
        let mut builder = PieceTreeBuilder::new();
        builder.accept_chunk("line1\r");
        builder.accept_chunk("\nline2\r");
        builder.accept_chunk("\nline3");
        let buf = builder.finish();
        verify_rb_invariants(&buf);
        assert_eq!(buf.eol(), EndOfLine::Crlf);
        assert_eq!(buf.line_count(), 3);
        assert_eq!(buf.line_content(0).as_deref(), Some("line1"));
        assert_eq!(buf.line_content(1).as_deref(), Some("line2"));
        assert_eq!(buf.line_content(2).as_deref(), Some("line3"));
    }

    #[test]
    fn differential_fuzz_against_string_oracle() {
        let snippets = [
            "fn main() {\n",
            "  let s = \"🦀✨\";\r\n",
            "日本語テスト\n",
            "a",
            "}\n",
            "hello world ",
        ];
        let mut oracle = String::from("initial line 0\r\nsecond 🦀 line\nthird line");
        let mut buf = PieceTreeTextBuffer::from_str(&oracle);
        verify_rb_invariants(&buf);

        // Deterministic xorshift64 PRNG for 400 random insert/delete operations.
        let mut seed: u64 = 0x5EED_CAFE_BABE_1234;
        let mut next_rand = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        for _ in 0..400 {
            let op = next_rand() % 3;
            if op != 0 || oracle.is_empty() {
                // Insert at a valid UTF-8 char boundary.
                let char_boundaries: Vec<usize> = oracle
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(oracle.len()))
                    .collect();
                let pos = char_boundaries[(next_rand() as usize) % char_boundaries.len()];
                let ins = snippets[(next_rand() as usize) % snippets.len()];
                oracle.insert_str(pos, ins);
                buf.insert_bytes(pos, ins);
            } else {
                // Delete between two valid UTF-8 char boundaries.
                let char_boundaries: Vec<usize> = oracle
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(oracle.len()))
                    .collect();
                let a = (next_rand() as usize) % char_boundaries.len();
                let b = (next_rand() as usize) % char_boundaries.len();
                let (lo, hi) = if a <= b {
                    (char_boundaries[a], char_boundaries[b])
                } else {
                    (char_boundaries[b], char_boundaries[a])
                };
                oracle.drain(lo..hi);
                buf.delete_bytes(lo, hi - lo);
            }

            verify_rb_invariants(&buf);
            assert_eq!(buf.text(), oracle);
            assert_eq!(buf.utf16_len(), oracle.encode_utf16().count());
        }
    }
}
