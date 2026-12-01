//! Base committer: wave-based direct and indirect commit decisions.

use std::collections::{HashMap, HashSet};

use crate::committee::Committee;
use crate::data::Data;
use crate::types::{AuthorityIndex, BlockReference, RoundNumber, StatementBlock};

/// Status of a leader in a wave: committed block, skipped, or undecided.
#[derive(Clone, Debug)]
pub enum LeaderStatus {
    Commit(Data<StatementBlock>),
    Skip(AuthorityIndex, RoundNumber),
    Undecided(AuthorityIndex, RoundNumber),
}

/// Wave-based committer: one leader per wave, direct commit if quorum in decision round, else indirect via anchor.
pub struct BaseCommitter {
    committee: Committee,
    wave_length: u64,
    leader_offset: u32,
}

impl BaseCommitter {
    pub fn new(committee: Committee, wave_length: u64, leader_offset: u32) -> Self {
        Self {
            committee,
            wave_length,
            leader_offset,
        }
    }

    fn leader_round(&self, wave: u64) -> RoundNumber {
        wave * self.wave_length
    }

    fn decision_round(&self, wave: u64) -> RoundNumber {
        wave * self.wave_length + self.wave_length - 1
    }

    /// Try to decide the leader for the given wave. Returns LeaderStatus.
    /// Direct: leader committed if there are quorum certificates in the decision round that include the leader's block.
    /// Indirect: if a later wave committed, we can decide this wave's leader by following the anchor.
    pub fn try_decide(
        &self,
        wave: u64,
        get_block: &impl Fn(&BlockReference) -> Option<Data<StatementBlock>>,
        get_round_blocks: &impl Fn(RoundNumber) -> Vec<BlockReference>,
    ) -> Option<LeaderStatus> {
        let leader_round = self.leader_round(wave);
        let decision_round = self.decision_round(wave);
        let leader_authority = self.committee.elect_leader(leader_round, self.leader_offset);
        let leader_round_refs = get_round_blocks(leader_round);
        let mut candidates = leader_round_refs.iter().filter(|r| r.authority == leader_authority);
        let leader_block_ref = candidates.next();
        if candidates.any(|other| Some(other) != leader_block_ref) {
            return Some(LeaderStatus::Undecided(leader_authority, leader_round));
        }

        // Count stake by distinct authority. Conflicting blocks from one authority contribute
        // to neither decision, even when they both include the same leader.
        let mut seen = HashSet::new();
        let mut votes = HashMap::new();
        for reference in get_round_blocks(decision_round) {
            if !seen.insert(reference.clone()) {
                continue;
            }
            if let Some(block) = get_block(&reference) {
                let supports = leader_block_ref.is_some_and(|leader| block.includes.contains(leader));
                votes.entry(reference.authority)
                    .and_modify(|vote| *vote = None)
                    .or_insert(Some(supports));
            }
        }

        let stake_for = |support| -> u64 {
            votes.iter().filter(|(_, vote)| **vote == Some(support))
                .filter_map(|(authority, _)| self.committee.authority(*authority))
                .map(|authority| authority.stake)
                .sum()
        };
        if stake_for(true) >= self.committee.quorum_threshold {
            return leader_block_ref.and_then(get_block).map(LeaderStatus::Commit);
        }
        if stake_for(false) >= self.committee.quorum_threshold {
            return Some(LeaderStatus::Skip(leader_authority, leader_round));
        }
        Some(LeaderStatus::Undecided(leader_authority, leader_round))
    }
}
