use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub kind: String,
    pub file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DependencyGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub cycles: Vec<Vec<String>>,
}

static NAMESPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"namespace\s+([\w\\]+)\s*;").expect("namespace pattern"));

static CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bclass\s+(\w+)").expect("class pattern"));

static USE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*use\s+([\w\\]+)(?:\s+as\s+\w+)?\s*;").expect("use pattern")
});

/// Builds a class-level dependency graph from `(relative path, source)` pairs.
/// Only `App\...` imports are resolved; external packages are not nodes.
pub fn build(files: &[(String, String)]) -> DependencyGraph {
    let mut declared: BTreeMap<String, String> = BTreeMap::new();

    for (path, text) in files {
        let Some(namespace) = NAMESPACE.captures(text) else {
            continue;
        };
        let Some(class) = CLASS.captures(text) else {
            continue;
        };
        let fqcn = format!("{}\\{}", &namespace[1], &class[1]);
        declared.insert(fqcn, path.clone());
    }

    let mut adjacency: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (_path, text) in files {
        let Some(namespace) = NAMESPACE.captures(text) else {
            continue;
        };
        let Some(class) = CLASS.captures(text) else {
            continue;
        };
        let fqcn = format!("{}\\{}", &namespace[1], &class[1]);

        let mut targets: BTreeSet<String> = BTreeSet::new();
        for statement in USE.captures_iter(text) {
            let target = &statement[1];
            if target.starts_with("App\\") && declared.contains_key(target) {
                targets.insert(target.to_string());
            }
        }

        adjacency.entry(fqcn).or_default().extend(targets);
    }

    let edges: Vec<GraphEdge> = adjacency
        .iter()
        .flat_map(|(from, targets)| {
            targets.iter().map(move |to| GraphEdge {
                from: from.clone(),
                to: to.clone(),
            })
        })
        .collect();

    let mut nodes: Vec<GraphNode> = adjacency
        .keys()
        .map(|id| GraphNode {
            id: id.clone(),
            kind: "class".to_string(),
            file: declared.get(id).cloned(),
        })
        .collect();

    // Include imported-but-declared nodes that have no outgoing edge of their own.
    for (id, file) in &declared {
        if !nodes.iter().any(|node| &node.id == id) {
            nodes.push(GraphNode {
                id: id.clone(),
                kind: "class".to_string(),
                file: Some(file.clone()),
            });
        }
    }
    nodes.sort_by(|left, right| left.id.cmp(&right.id));

    let cycles = find_cycles(&adjacency);

    DependencyGraph {
        nodes,
        edges,
        cycles,
    }
}

struct Tarjan<'a> {
    graph: &'a BTreeMap<String, Vec<String>>,
    index: usize,
    indices: BTreeMap<String, usize>,
    low: BTreeMap<String, usize>,
    stack: Vec<String>,
    on_stack: BTreeSet<String>,
    result: Vec<Vec<String>>,
}

fn find_cycles(graph: &BTreeMap<String, Vec<String>>) -> Vec<Vec<String>> {
    let mut tarjan = Tarjan {
        graph,
        index: 0,
        indices: BTreeMap::new(),
        low: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        result: Vec::new(),
    };

    let nodes: Vec<String> = graph.keys().cloned().collect();
    for node in nodes {
        if !tarjan.indices.contains_key(&node) {
            tarjan.connect(&node);
        }
    }

    let mut cycles = tarjan.result;
    cycles.sort();
    cycles
}

impl Tarjan<'_> {
    fn connect(&mut self, node: &str) {
        let current = self.index;
        self.indices.insert(node.to_string(), current);
        self.low.insert(node.to_string(), current);
        self.index += 1;
        self.stack.push(node.to_string());
        self.on_stack.insert(node.to_string());

        let targets = self.graph.get(node).cloned().unwrap_or_default();
        for target in targets {
            if !self.indices.contains_key(&target) {
                self.connect(&target);
                let target_low = *self.low.get(&target).unwrap_or(&0);
                let node_low = *self.low.get(node).unwrap_or(&0);
                self.low.insert(node.to_string(), node_low.min(target_low));
            } else if self.on_stack.contains(&target) {
                let target_index = *self.indices.get(&target).unwrap_or(&0);
                let node_low = *self.low.get(node).unwrap_or(&0);
                self.low
                    .insert(node.to_string(), node_low.min(target_index));
            }
        }

        let node_low = *self.low.get(node).unwrap_or(&0);
        let node_index = *self.indices.get(node).unwrap_or(&0);

        if node_low == node_index {
            let mut component = Vec::new();
            while let Some(item) = self.stack.pop() {
                self.on_stack.remove(&item);
                let done = item == node;
                component.push(item);
                if done {
                    break;
                }
            }

            let self_loop = self
                .graph
                .get(node)
                .map(|targets| targets.iter().any(|target| target == node))
                .unwrap_or(false);

            if component.len() > 1 || self_loop {
                component.sort();
                self.result.push(component);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, namespace: &str, class: &str, uses: &[&str]) -> (String, String) {
        let mut source = format!("<?php\nnamespace {namespace};\n");
        for target in uses {
            source.push_str(&format!("use {target};\n"));
        }
        source.push_str(&format!("class {class} {{}}\n"));
        (path.to_string(), source)
    }

    #[test]
    fn links_imports_inside_the_same_root() {
        let files = vec![
            file(
                "app/Services/A.php",
                "App\\Services",
                "A",
                &["App\\Services\\B"],
            ),
            file("app/Services/B.php", "App\\Services", "B", &[]),
        ];
        let graph = build(&files);
        assert!(
            graph
                .edges
                .iter()
                .any(|edge| edge.from == "App\\Services\\A" && edge.to == "App\\Services\\B")
        );
        assert!(graph.cycles.is_empty());
    }

    #[test]
    fn detects_a_two_node_cycle() {
        let files = vec![
            file("app/A.php", "App", "A", &["App\\B"]),
            file("app/B.php", "App", "B", &["App\\A"]),
        ];
        let graph = build(&files);
        assert_eq!(graph.cycles.len(), 1);
        assert_eq!(
            graph.cycles[0],
            vec!["App\\A".to_string(), "App\\B".to_string()]
        );
    }

    #[test]
    fn detects_a_self_loop() {
        let files = vec![file("app/A.php", "App", "A", &["App\\A"])];
        let graph = build(&files);
        assert_eq!(graph.cycles.len(), 1);
    }

    #[test]
    fn ignores_external_packages() {
        let files = vec![file(
            "app/A.php",
            "App",
            "A",
            &["Illuminate\\Support\\Facades\\DB"],
        )];
        let graph = build(&files);
        assert!(graph.edges.is_empty());
    }
}
