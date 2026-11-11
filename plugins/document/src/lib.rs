//! The document: the node everything else is inside, holding blocks one under another.

use std::sync::Arc;

use ed_api::layout::{Flow, Model};
use ed_api::model::NodePos;
use ed_api::{Content, Name, NodeSpec, Plugin, Problem, RegisterError, Registrar, Touched, kind_id};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "document";
pub const NODE: &str = "doc";

#[derive(Clone, Copy, Debug, Default)]
pub struct Document;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Document)
}

impl Plugin for Document {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let node = Name::new(NODE);
        let children = vec![Name::new(paragraph::BLOCK)];
        r.node(NodeSpec {
            name: node.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        r.root(&node)?;
        r.layout(&node, Model::Flow(Flow::default()))?;
        // A document left with nothing in it gets an empty paragraph.
        let (doc, para) = (kind_id(&node), kind_id(&Name::new(paragraph::NODE)));
        r.normaliser(0, move |tx| {
            let problems = match tx.touched() {
                Touched::All => tx.schema().problems(tx.doc()),
                Touched::Nodes(nodes) => tx.schema().problems_in(tx.doc(), nodes.iter().copied()),
            };
            for problem in problems {
                if let Problem::TooFew { node, .. } = problem
                    && tx.doc().node(node).is_some_and(|found| found.kind() == doc)
                {
                    tx.insert_node(para, NodePos::FirstIn(node))?;
                }
            }
            Ok(())
        });
        Ok(())
    }
}
