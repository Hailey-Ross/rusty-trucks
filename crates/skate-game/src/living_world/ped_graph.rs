//! The stock ped AI graph (`Pedestrian.stategraph`) on the shared graph runtime, ops parsed into `PedOp`.
//! Details: docs/hails-additions/26g-living-world-ped-interactions.md#ped-ai-graph-loading

use crate::graph_runtime::{load_graph, LoadedGraph};
use skate_core::living_world::peds::{brain::PedOp, skate1_guard, skate1_ops};
use skate_data::state_graph::attributes::Attributes;
use std::collections::BTreeMap;
use std::path::Path;

/// Asset-root relative paths of the stock ped graphs.
pub(crate) const AI_GRAPH: &str = "private/stock/data/state/livingworldentities/pedestrian/Pedestrian.stategraph";
pub(crate) const CONVERSATION_GRAPH: &str = "private/stock/data/state/livingworldentities/pedestrian/plugin/conversation.stategraph";
pub(crate) const MOTION_GRAPH: &str = "private/stock/data/state/livingworldentities/pedestrian/MotionGraph_Pedestrian.stategraph";

/// The compiled graph of an entity's `ai_graph` source.
pub(crate) fn stategraph_path(source: &str) -> String {
    format!("private/stock/data/{}.stategraph", source.trim_end_matches(".xml"))
}

/// The ped AI graph, compiled, with its operations parsed per behavior and condition id.
pub(crate) struct PedGraph {
    pub graph: LoadedGraph,
    pub behaviors: Vec<PedOp>,
    pub conditions: Vec<PedOp>,
    /// The first Skate's graph, read with its own operations.
    pub first: bool,
    /// Skate 2's graph, read with the operations it shares with the first Skate's.
    pub second: bool,
    /// A security guard's graph of the first Skate.
    pub guards: bool,
}

impl PedGraph {
    pub fn load(root: &Path, relative: &str) -> Result<Self, String> {
        let graph = load_graph(root, relative)?;
        let guards = graph.binding.operations.iter().any(|o| o.name == skate1_guard::MARKER);
        let first = guards || graph.binding.operations.iter().any(|o| o.name == skate1_ops::MARKER);
        let second = !first && graph.binding.operations.iter().any(|o| o.name == skate1_ops::SECOND_MARKER);
        let parse = if first {
            PedOp::parse_first
        } else if second {
            PedOp::parse_second
        } else {
            PedOp::parse
        };
        let op = |operation: usize| {
            let o = &graph.binding.operations[operation];
            let attributes = Attributes::new(&graph.source.elements[o.element].attributes);
            let text = |k: &str| attributes.text(k).map(str::to_string);
            let float = |k: &str| attributes.get(k).map(|a| f32::from_bits(a.float_bits));
            parse(&o.name, &text, &float)
        };
        let behaviors = graph.runtime.operations.behaviors.iter().map(|&o| op(o)).collect();
        let conditions = graph.runtime.operations.conditions.iter().map(|&o| op(o)).collect();
        Ok(Self { graph, behaviors, conditions, first, second, guards })
    }

    /// The graph of a game whose people follow the roads' sidewalks instead of a navmesh.
    pub fn on_sidewalks(&self) -> bool {
        self.first || self.second
    }

    /// Operation names not ported yet, with how often the graph uses each.
    pub fn pending(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for op in self.behaviors.iter().chain(&self.conditions) {
            if let PedOp::Pending { name } = op {
                *out.entry(name.clone()).or_insert(0) += 1;
            }
        }
        out
    }
}
