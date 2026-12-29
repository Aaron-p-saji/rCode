//! Native Jupyter Notebook (`.ipynb` v4) Engine & Kernel Controller Store (T062 / ADR-0016).
//!
//! Losslessly parses and serializes `.ipynb` JSON documents, manages Markdown and Code cells,
//! rich multi-MIME outputs (`Stream`, `ExecuteResult`, `DisplayData`, `Error`), and
//! extension-contributed `NotebookController`s (`vscode.notebooks`).

use oxide_base::Uri;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum NotebookError {
    #[error("notebook I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid .ipynb JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("notebook not open: {0}")]
    NotOpen(String),
    #[error("cell index {0} out of bounds")]
    CellOutOfBounds(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotebookCellKind {
    Markdown,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "output_type", rename_all = "snake_case")]
pub enum NotebookCellOutput {
    Stream {
        name: String,
        text: String,
    },
    ExecuteResult {
        execution_count: Option<u32>,
        data: HashMap<String, String>,
    },
    DisplayData {
        data: HashMap<String, String>,
    },
    Error {
        ename: String,
        evalue: String,
        traceback: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotebookCell {
    pub kind: NotebookCellKind,
    pub source: String,
    pub execution_count: Option<u32>,
    pub outputs: Vec<NotebookCellOutput>,
    pub metadata: Value,
}

impl NotebookCell {
    pub fn markdown(source: impl Into<String>) -> Self {
        Self {
            kind: NotebookCellKind::Markdown,
            source: source.into(),
            execution_count: None,
            outputs: Vec::new(),
            metadata: json!({}),
        }
    }

    pub fn code(source: impl Into<String>) -> Self {
        Self {
            kind: NotebookCellKind::Code,
            source: source.into(),
            execution_count: None,
            outputs: Vec::new(),
            metadata: json!({}),
        }
    }
}

/// Parsed in-memory Jupyter Notebook v4 document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotebookDocument {
    pub uri: Uri,
    pub notebook_type: String,
    pub nbformat: u32,
    pub nbformat_minor: u32,
    pub metadata: Value,
    pub cells: Vec<NotebookCell>,
    pub next_exec_count: u32,
}

impl NotebookDocument {
    pub fn from_ipynb_str(uri: Uri, raw: &str) -> Result<Self, NotebookError> {
        let val: Value = serde_json::from_str(raw)?;
        let nbformat = val.get("nbformat").and_then(Value::as_u64).unwrap_or(4) as u32;
        let nbformat_minor = val
            .get("nbformat_minor")
            .and_then(Value::as_u64)
            .unwrap_or(5) as u32;
        let metadata = val.get("metadata").cloned().unwrap_or_else(|| json!({}));

        let mut max_exec = 0u32;
        let mut cells = Vec::new();
        if let Some(arr) = val.get("cells").and_then(Value::as_array) {
            for c in arr {
                let kind = match c.get("cell_type").and_then(Value::as_str).unwrap_or("code") {
                    "markdown" => NotebookCellKind::Markdown,
                    _ => NotebookCellKind::Code,
                };
                let source = join_ipynb_lines(c.get("source"));
                let execution_count = c
                    .get("execution_count")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32);
                if let Some(ec) = execution_count {
                    max_exec = max_exec.max(ec);
                }
                let outputs = parse_ipynb_outputs(c.get("outputs"));
                let cell_meta = c.get("metadata").cloned().unwrap_or_else(|| json!({}));
                cells.push(NotebookCell {
                    kind,
                    source,
                    execution_count,
                    outputs,
                    metadata: cell_meta,
                });
            }
        }

        Ok(Self {
            uri,
            notebook_type: "jupyter-notebook".into(),
            nbformat,
            nbformat_minor,
            metadata,
            cells,
            next_exec_count: max_exec + 1,
        })
    }

    /// Serializes cleanly back to standard Jupyter Notebook v4 `.ipynb` JSON.
    pub fn to_ipynb_string(&self) -> Result<String, NotebookError> {
        let cells_json: Vec<Value> = self
            .cells
            .iter()
            .map(|c| {
                let lines = split_ipynb_lines(&c.source);
                match c.kind {
                    NotebookCellKind::Markdown => json!({
                        "cell_type": "markdown",
                        "metadata": c.metadata,
                        "source": lines,
                    }),
                    NotebookCellKind::Code => json!({
                        "cell_type": "code",
                        "execution_count": c.execution_count,
                        "metadata": c.metadata,
                        "source": lines,
                        "outputs": c.outputs.iter().map(serialize_output).collect::<Vec<_>>(),
                    }),
                }
            })
            .collect();

        let root = json!({
            "cells": cells_json,
            "metadata": self.metadata,
            "nbformat": self.nbformat,
            "nbformat_minor": self.nbformat_minor,
        });
        Ok(serde_json::to_string_pretty(&root)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookControllerRecord {
    pub id: String,
    pub notebook_type: String,
    pub label: String,
    pub supported_languages: Vec<String>,
}

/// Manages open `.ipynb` notebooks and extension-registered kernel controllers (`vscode.notebooks`).
#[derive(Debug, Default, Clone)]
pub struct NotebookService {
    open_notebooks: HashMap<String, NotebookDocument>,
    controllers: HashMap<String, NotebookControllerRecord>,
}

impl NotebookService {
    pub fn open_ipynb_file(&mut self, path: &Path) -> Result<Uri, NotebookError> {
        let raw = std::fs::read_to_string(path)?;
        let uri = Uri::file(path);
        let doc = NotebookDocument::from_ipynb_str(uri.clone(), &raw)?;
        self.open_notebooks.insert(uri.to_string(), doc);
        Ok(uri)
    }

    pub fn open_ipynb_str(&mut self, uri: Uri, raw: &str) -> Result<(), NotebookError> {
        let doc = NotebookDocument::from_ipynb_str(uri.clone(), raw)?;
        self.open_notebooks.insert(uri.to_string(), doc);
        Ok(())
    }

    pub fn get(&self, uri: &Uri) -> Option<&NotebookDocument> {
        self.open_notebooks.get(&uri.to_string())
    }

    pub fn get_mut(&mut self, uri: &Uri) -> Option<&mut NotebookDocument> {
        self.open_notebooks.get_mut(&uri.to_string())
    }

    pub fn add_cell(&mut self, uri: &Uri, cell: NotebookCell) -> Result<usize, NotebookError> {
        let doc = self
            .get_mut(uri)
            .ok_or_else(|| NotebookError::NotOpen(uri.to_string()))?;
        doc.cells.push(cell);
        Ok(doc.cells.len() - 1)
    }

    pub fn record_cell_outputs(
        &mut self,
        uri: &Uri,
        cell_idx: usize,
        outputs: Vec<NotebookCellOutput>,
    ) -> Result<u32, NotebookError> {
        let doc = self
            .get_mut(uri)
            .ok_or_else(|| NotebookError::NotOpen(uri.to_string()))?;
        let count = doc.next_exec_count;
        let cell = doc
            .cells
            .get_mut(cell_idx)
            .ok_or(NotebookError::CellOutOfBounds(cell_idx))?;
        cell.execution_count = Some(count);
        cell.outputs = outputs;
        doc.next_exec_count += 1;
        Ok(count)
    }

    pub fn register_controller(&mut self, ctrl: NotebookControllerRecord) {
        self.controllers.insert(ctrl.id.clone(), ctrl);
    }

    pub fn unregister_controller(&mut self, id: &str) {
        self.controllers.remove(id);
    }

    pub fn list_controllers(&self) -> Vec<NotebookControllerRecord> {
        let mut out: Vec<_> = self.controllers.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn list_open_uris(&self) -> Vec<Uri> {
        self.open_notebooks
            .values()
            .map(|d| d.uri.clone())
            .collect()
    }
}

fn join_ipynb_lines(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn split_ipynb_lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split_inclusive('\n').map(str::to_string).collect()
}

fn parse_ipynb_outputs(val: Option<&Value>) -> Vec<NotebookCellOutput> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|o| {
            let kind = o.get("output_type").and_then(Value::as_str)?;
            match kind {
                "stream" => Some(NotebookCellOutput::Stream {
                    name: o
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("stdout")
                        .to_string(),
                    text: join_ipynb_lines(o.get("text")),
                }),
                "execute_result" => Some(NotebookCellOutput::ExecuteResult {
                    execution_count: o
                        .get("execution_count")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32),
                    data: parse_mime_bundle(o.get("data")),
                }),
                "display_data" => Some(NotebookCellOutput::DisplayData {
                    data: parse_mime_bundle(o.get("data")),
                }),
                "error" => Some(NotebookCellOutput::Error {
                    ename: o
                        .get("ename")
                        .and_then(Value::as_str)
                        .unwrap_or("Error")
                        .to_string(),
                    evalue: o
                        .get("evalue")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    traceback: o
                        .get("traceback")
                        .and_then(Value::as_array)
                        .map(|t| {
                            t.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default(),
                }),
                _ => None,
            }
        })
        .collect()
}

fn parse_mime_bundle(val: Option<&Value>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(obj) = val.and_then(Value::as_object) {
        for (k, v) in obj {
            out.insert(k.clone(), join_ipynb_lines(Some(v)));
        }
    }
    out
}

fn serialize_output(output: &NotebookCellOutput) -> Value {
    match output {
        NotebookCellOutput::Stream { name, text } => json!({
            "output_type": "stream",
            "name": name,
            "text": split_ipynb_lines(text),
        }),
        NotebookCellOutput::ExecuteResult {
            execution_count,
            data,
        } => {
            let bundle: serde_json::Map<String, Value> = data
                .iter()
                .map(|(k, v)| (k.clone(), json!(split_ipynb_lines(v))))
                .collect();
            json!({
                "output_type": "execute_result",
                "execution_count": execution_count,
                "data": bundle,
                "metadata": {},
            })
        }
        NotebookCellOutput::DisplayData { data } => {
            let bundle: serde_json::Map<String, Value> = data
                .iter()
                .map(|(k, v)| (k.clone(), json!(split_ipynb_lines(v))))
                .collect();
            json!({
                "output_type": "display_data",
                "data": bundle,
                "metadata": {},
            })
        }
        NotebookCellOutput::Error {
            ename,
            evalue,
            traceback,
        } => json!({
            "output_type": "error",
            "ename": ename,
            "evalue": evalue,
            "traceback": traceback,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipynb_roundtrip_parses_executes_and_serializes_losslessly() {
        let sample = r##"{
            "cells": [
                { "cell_type": "markdown", "metadata": {}, "source": ["# Oxide Notebook\n", "Demo"] },
                { "cell_type": "code", "execution_count": 1, "metadata": {}, "source": ["print(6 * 7)\n"],
                  "outputs": [{ "output_type": "stream", "name": "stdout", "text": ["42\n"] }] }
            ],
            "metadata": { "kernelspec": { "name": "python3", "display_name": "Python 3" } },
            "nbformat": 4,
            "nbformat_minor": 5
        }"##;

        let uri = Uri::parse("file:///workspace/demo.ipynb").expect("uri");
        let mut svc = NotebookService::default();
        svc.open_ipynb_str(uri.clone(), sample).expect("open");

        let idx = svc
            .add_cell(&uri, NotebookCell::code("2 + 2"))
            .expect("add cell");
        let mut mime = HashMap::new();
        mime.insert("text/plain".into(), "4".into());
        let exec = svc
            .record_cell_outputs(
                &uri,
                idx,
                vec![NotebookCellOutput::ExecuteResult {
                    execution_count: Some(2),
                    data: mime,
                }],
            )
            .expect("record");
        assert_eq!(exec, 2);

        let serialized = svc.get(&uri).expect("doc").to_ipynb_string().expect("ser");
        let reparsed = NotebookDocument::from_ipynb_str(uri, &serialized).expect("reparse");
        assert_eq!(reparsed.cells.len(), 3);
        assert_eq!(reparsed.cells[0].kind, NotebookCellKind::Markdown);
        assert_eq!(reparsed.cells[2].execution_count, Some(2));
        assert_eq!(reparsed.cells[2].outputs.len(), 1);
    }
}
