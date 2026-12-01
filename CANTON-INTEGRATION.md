# Canton pilot patch review

Imported November 30, 2026 from the private Void Canton pilot at commit
`9240706d5955a70840f8334753657805e20f2d37`, over Mysticeti base `81920ad`.

The existing patches make dependency-ready ordering deterministic, sign and hash
the same unsigned block representation while checking its digest, and count
stake by distinct non-equivocating authorities. Duplicate references do not add
stake; conflicting leader candidates remain undecided.

The signing representation changes compatibility. This branch is for review;
do not deploy it into a mixed-version committee or reinterpret persisted blocks
without a separate compatibility and migration decision. These patches do not
establish production BFT availability or independent review.

Validation: core tests and regression cases for ordering, signed block tampering,
and duplicate/equivocating authorities. No existing deployment, database, key or
network service is changed by source publication.
