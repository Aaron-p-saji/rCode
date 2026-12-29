//! Transitive `extensionPack` and `extensionDependencies` DAG resolver with cycle protection (T026).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Deterministic topological installation plan computed over `extensionDependencies` & `extensionPack`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyGraphPlan {
    /// Extensions ordered so dependencies always mount before dependents.
    pub install_order: Vec<String>,
    /// Any dependency cycles encountered and safely broken without infinite recursion.
    pub cycles_detected: Vec<Vec<String>>,
    /// Directed dependency adjacency table (`ext_id -> [required_ids]`).
    pub edges: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

/// Computes a cycle-safe, deduplicated topological install order (dependencies first).
pub fn resolve_dependency_order(
    roots: &[String],
    edges: &HashMap<String, Vec<String>>,
) -> DependencyGraphPlan {
    let mut state: HashMap<String, VisitState> = HashMap::new();
    let mut path_stack: Vec<String> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    let mut emitted: HashSet<String> = HashSet::new();
    let mut cycles: Vec<Vec<String>> = Vec::new();

    for root in roots {
        let canonical = root.to_ascii_lowercase();
        dfs(
            &canonical,
            edges,
            &mut state,
            &mut path_stack,
            &mut order,
            &mut emitted,
            &mut cycles,
        );
    }

    DependencyGraphPlan {
        install_order: order,
        cycles_detected: cycles,
        edges: edges.clone(),
    }
}

fn dfs(
    node: &str,
    edges: &HashMap<String, Vec<String>>,
    state: &mut HashMap<String, VisitState>,
    path_stack: &mut Vec<String>,
    order: &mut Vec<String>,
    emitted: &mut HashSet<String>,
    cycles: &mut Vec<Vec<String>>,
) {
    match state.get(node).copied() {
        Some(VisitState::Visited) => return,
        Some(VisitState::Visiting) => {
            if let Some(pos) = path_stack.iter().position(|x| x == node) {
                let mut cycle = path_stack[pos..].to_vec();
                cycle.push(node.to_string());
                cycles.push(cycle);
            }
            return;
        }
        None => {}
    }

    state.insert(node.to_string(), VisitState::Visiting);
    path_stack.push(node.to_string());

    if let Some(neighbors) = edges.get(node) {
        for dep in neighbors {
            let dep_key = dep.to_ascii_lowercase();
            dfs(&dep_key, edges, state, path_stack, order, emitted, cycles);
        }
    }

    path_stack.pop();
    state.insert(node.to_string(), VisitState::Visited);
    if emitted.insert(node.to_string()) {
        order.push(node.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_diamond_dependencies_in_topological_order() {
        let mut edges = HashMap::new();
        edges.insert("pack.app".into(), vec!["ext.b".into(), "ext.c".into()]);
        edges.insert("ext.b".into(), vec!["core.base".into()]);
        edges.insert("ext.c".into(), vec!["core.base".into()]);

        let plan = resolve_dependency_order(&["pack.app".into()], &edges);
        assert!(plan.cycles_detected.is_empty());
        assert_eq!(
            plan.install_order,
            vec!["core.base", "ext.b", "ext.c", "pack.app"]
        );
    }

    #[test]
    fn detects_and_breaks_cycles_without_infinite_recursion() {
        let mut edges = HashMap::new();
        edges.insert("ext.a".into(), vec!["ext.b".into()]);
        edges.insert("ext.b".into(), vec!["ext.a".into()]);

        let plan = resolve_dependency_order(&["ext.a".into()], &edges);
        assert_eq!(plan.cycles_detected.len(), 1);
        assert_eq!(plan.install_order.len(), 2);
    }
}
