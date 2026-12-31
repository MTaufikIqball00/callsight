# Smart contract checklist

**Access control.** Every state-changing external function: who may call it, and is that enforced? Initialisers protected and run once. No `tx.origin` for authorisation. Admin powers listed for users; multisig or timelock for critical ones.

**Reentrancy.** Checks, effects, interactions. Includes token callbacks (ERC-777, ERC-721/1155 receivers), cross-function and cross-contract cases, and read-only reentrancy through view functions that others price from.

**Arithmetic.** Multiply before dividing. Round against the user and in favour of the protocol. Decimals differ between tokens. Review `unchecked`, casts to smaller types and compilers before 0.8. First-deposit share inflation in vaults.

**Tokens.** Missing return values (use a safe-transfer library), fee on transfer, rebasing, blocklists, approval races, permit front-running.

**Oracles.** Spot prices can be moved within one transaction. Check staleness, decimals, sequencer status on rollups, and the fallback.

**Signatures.** EIP-712 domain with chain id and contract, nonce, expiry, malleability, zero address from failed `ecrecover`, EIP-1271 for contract wallets.

**Upgrades.** Storage layout only appended, gaps or namespaced storage, initialiser instead of constructor, implementation locked, who can upgrade.

**Ordering and denial of service.** Slippage limits and deadlines, commit-reveal where needed, no unbounded loops, pull instead of push payments, a reverting recipient must not block others.

**Tests.** Unit, fuzz with realistic bounds, invariants over call sequences, fork tests for integrations, attacker contracts. Static analysis output needs triage.

**Off-chain.** Handle reorganisations and confirmations, idempotent event processing by transaction hash and log index, pending, replaced and dropped transactions, chain-id checks, never hold user keys.

**Solana and similar.** Account ownership, signer and writable checks, PDA seeds and canonical bump, account type confusion, checked CPI targets.

Work on local chains or forks. Broadcasting needs explicit approval of that action.
