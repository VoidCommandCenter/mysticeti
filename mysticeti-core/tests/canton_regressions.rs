use mysticeti_core::consensus::{BaseCommitter, LeaderStatus};
use mysticeti_core::{
    block_digest, verify_block, Authority, AuthorityIndex, BlockDigest, BlockReference,
    BlockSignature, Committee, Data, EpochNumber, PublicKey, SecretKey, StatementBlock,
};

fn block(
    authority: u64,
    round: u64,
    digest: u8,
    includes: Vec<BlockReference>,
) -> Data<StatementBlock> {
    Data::new(StatementBlock::new(
        AuthorityIndex(authority),
        round,
        BlockDigest([digest; 32]),
        includes,
        vec![],
        EpochNumber(0),
        BlockSignature(vec![]),
    ))
}

fn decide(blocks: &[Data<StatementBlock>], decisions: Vec<BlockReference>) -> LeaderStatus {
    let committee = Committee {
        authorities: (0..4)
            .map(|i| Authority {
                stake: 1,
                public_key: PublicKey([i; 32]),
                hostname: format!("test-{i}"),
            })
            .collect(),
        epoch: EpochNumber(0),
        validity_threshold: 2,
        quorum_threshold: 3,
    };
    BaseCommitter::new(committee, 3, 0)
        .try_decide(
            0,
            &|reference| blocks.iter().find(|b| b.reference() == *reference).cloned(),
            &|round| {
                if round == 2 {
                    decisions.clone()
                } else {
                    blocks
                        .iter()
                        .filter(|b| b.round == round)
                        .map(|b| b.reference())
                        .collect()
                }
            },
        )
        .unwrap()
}

#[test]
fn signed_block_round_trips_and_rejects_tampering() {
    // Deliberately synthetic test-only signing key.
    let key = SecretKey::from_bytes(&[7; 32]).unwrap();
    let mut value = StatementBlock::new(
        AuthorityIndex(0),
        1,
        BlockDigest([0; 32]),
        vec![],
        vec![],
        EpochNumber(0),
        BlockSignature(vec![]),
    );
    (value.digest, value.signature) = key.sign_block(&value);
    assert_eq!(block_digest(&value), value.digest);
    assert!(verify_block(&value, &key.public_key()).is_ok());
    let mut bad_digest = value.clone();
    bad_digest.digest.0[0] ^= 1;
    assert!(verify_block(&bad_digest, &key.public_key()).is_err());
    let mut bad_content = value.clone();
    bad_content.round += 1;
    assert!(verify_block(&bad_content, &key.public_key()).is_err());
    let wrong = SecretKey::from_bytes(&[8; 32]).unwrap();
    assert!(verify_block(&value, &wrong.public_key()).is_err());
    value.signature.0[0] ^= 1;
    assert!(verify_block(&value, &key.public_key()).is_err());
}

#[test]
fn duplicate_references_and_equivocating_authorities_cannot_form_quorum() {
    let leader = block(0, 0, 1, vec![]);
    let vote = block(1, 2, 2, vec![leader.reference()]);
    assert!(matches!(
        decide(&[leader.clone(), vote.clone()], vec![vote.reference(); 3]),
        LeaderStatus::Undecided(_, _)
    ));
    let conflicting = block(1, 2, 3, vec![leader.reference()]);
    let other = block(2, 2, 4, vec![leader.reference()]);
    assert!(matches!(
        decide(
            &[leader, vote.clone(), conflicting.clone(), other.clone()],
            vec![vote.reference(), conflicting.reference(), other.reference()],
        ),
        LeaderStatus::Undecided(_, _)
    ));
}

#[test]
fn commit_and_skip_require_distinct_matching_votes() {
    let leader = block(0, 0, 1, vec![]);
    let votes: Vec<_> = (1..4)
        .map(|i| block(i, 2, i as u8 + 1, vec![leader.reference()]))
        .collect();
    let mut blocks = vec![leader.clone()];
    blocks.extend(votes.clone());
    assert!(matches!(
        decide(&blocks, votes.iter().map(|b| b.reference()).collect()),
        LeaderStatus::Commit(_)
    ));
    let no_vote = block(3, 2, 9, vec![]);
    assert!(matches!(
        decide(
            &[
                leader.clone(),
                votes[0].clone(),
                votes[1].clone(),
                no_vote.clone()
            ],
            vec![
                votes[0].reference(),
                votes[1].reference(),
                no_vote.reference()
            ],
        ),
        LeaderStatus::Undecided(_, _)
    ));
    let rejecting: Vec<_> = (1..4).map(|i| block(i, 2, i as u8 + 10, vec![])).collect();
    blocks = vec![leader];
    blocks.extend(rejecting.clone());
    assert!(matches!(
        decide(&blocks, rejecting.iter().map(|b| b.reference()).collect()),
        LeaderStatus::Skip(_, _)
    ));
}

#[test]
fn conflicting_leaders_remain_undecided() {
    let leader = block(0, 0, 1, vec![]);
    let conflict = block(0, 0, 2, vec![]);
    let votes: Vec<_> = (1..4)
        .map(|i| block(i, 2, i as u8 + 3, vec![leader.reference()]))
        .collect();
    let mut blocks = vec![leader, conflict];
    blocks.extend(votes.clone());
    assert!(matches!(
        decide(&blocks, votes.iter().map(|b| b.reference()).collect()),
        LeaderStatus::Undecided(_, _)
    ));
}
