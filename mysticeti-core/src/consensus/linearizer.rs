//! Linearizer: turn committed leaders into an ordered CommittedSubDag of blocks.

use crate::data::Data;
use crate::types::StatementBlock;

/// Ordered sequence of committed blocks for execution.
#[derive(Clone, Debug)]
pub struct CommittedSubDag {
    pub blocks: Vec<Data<StatementBlock>>,
}

/// Converts committed leader blocks (from committer) into a causal order for execution.
pub struct Linearizer;

impl Linearizer {
    pub fn new() -> Self {
        Self
    }

    /// Order the committed leader blocks: respect DAG causality (includes) so each block's
    /// dependencies appear before it. Use topological sort.
    pub fn linearize(&self, committed_leaders: Vec<Data<StatementBlock>>) -> CommittedSubDag {
        if committed_leaders.is_empty() {
            return CommittedSubDag { blocks: vec![] };
        }
        let refs: std::collections::HashMap<_, _> = committed_leaders
            .iter()
            .map(|b| (b.reference(), b.clone()))
            .collect();
        let mut in_degree: std::collections::HashMap<crate::types::BlockReference, usize> =
            committed_leaders.iter().map(|b| (b.reference(), 0)).collect();
        for b in &committed_leaders {
            let b_ref = b.reference();
            for inc in &b.includes {
                if refs.contains_key(inc) {
                    *in_degree.get_mut(&b_ref).unwrap() += 1;
                }
            }
        }
        // Replicas must choose the same next block when multiple dependencies are satisfied.
        let order_key = |r: &crate::types::BlockReference| (r.round, r.authority.0, r.digest.0);
        let mut ready: std::collections::BTreeMap<_, _> = in_degree
            .iter()
            .filter(|(_, &degree)| degree == 0)
            .map(|(reference, _)| (order_key(reference), reference.clone()))
            .collect();
        let mut result = Vec::with_capacity(refs.len());
        while let Some((_, reference)) = ready.pop_first() {
            result.push(refs[&reference].clone());
            for other in &committed_leaders {
                let other_ref = other.reference();
                if other_ref != reference && other.includes.iter().any(|r| r == &reference) {
                    if let Some(degree) = in_degree.get_mut(&other_ref) {
                        *degree -= 1;
                        if *degree == 0 {
                            ready.insert(order_key(&other_ref), other_ref);
                        }
                    }
                }
            }
        }
        CommittedSubDag { blocks: result }
    }
}

impl Default for Linearizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Data;
    use crate::types::{AuthorityIndex, BlockDigest, BlockSignature, EpochNumber, StatementBlock};

    #[test]
    fn linearize_empty() {
        let l = Linearizer::new();
        let subdag = l.linearize(vec![]);
        assert!(subdag.blocks.is_empty());
    }

    #[test]
    fn linearize_single() {
        let block = StatementBlock::new(
            AuthorityIndex(0),
            0,
            BlockDigest([0u8; 32]),
            vec![],
            vec![],
            EpochNumber(0),
            BlockSignature(vec![]),
        );
        let l = Linearizer::new();
        let subdag = l.linearize(vec![Data::new(block)]);
        assert_eq!(subdag.blocks.len(), 1);
    }

    #[test]
    fn linearization_is_stable_and_preserves_dependencies() {
        let block = |authority, digest, includes| {
            Data::new(StatementBlock::new(
                AuthorityIndex(authority),
                0,
                BlockDigest([digest; 32]),
                includes,
                vec![],
                EpochNumber(0),
                BlockSignature(vec![]),
            ))
        };
        let first = block(1, 1, vec![]);
        let second = block(2, 2, vec![]);
        let child = block(0, 3, vec![second.reference()]);
        let expected = vec![first.reference(), second.reference(), child.reference()];
        for inputs in [
            vec![child.clone(), first.clone(), second.clone()],
            vec![second.clone(), child.clone(), first.clone()],
            vec![first.clone(), second.clone(), child.clone()],
        ] {
            let actual: Vec<_> = Linearizer::new()
                .linearize(inputs)
                .blocks
                .iter()
                .map(|block| block.reference())
                .collect();
            assert_eq!(actual, expected);
        }
    }
}

