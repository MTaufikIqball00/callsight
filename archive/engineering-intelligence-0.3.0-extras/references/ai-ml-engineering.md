# AI and machine learning checklist

**Data.** Origin and licence, label process and agreement, duplicates across splits, class balance, missingness, shift between collection and use.

**Leakage tests**
- Fit scalers, encoders, imputers, vocabularies and feature selection on training data only.
- Split by entity (user, patient, document) when rows share one, by time when predicting the future.
- Remove near-duplicates before splitting.
- A single feature with extraordinary power, or a score far above published results, is leakage until disproved.

**Splits.** Tune on validation, touch the test set once. Small data: cross-validation, nested when also tuning.

**Baseline.** Majority class, last value, linear model, or the existing rule. Report the difference from it.

**Metrics.** Match the cost of errors. Imbalanced: PR-AUC, recall at fixed precision; accuracy misleads. Add calibration if probabilities are used. Report by segment, with variation over seeds or a bootstrap interval.

**Training problems.** Overfit one small batch first; failure there is a bug. Check loss scale at start, learning rate, gradient norms, masking and padding, train/eval mode, tokenizer and model pairing, mixed-precision overflow.

**LLM applications.** Fixed evaluation set with expected results, versioned prompts, structured output validated in code, defined behaviour for refusal, truncation and timeout. Treat retrieved and user text as untrusted: it must not gain tool permissions. A model used as judge needs checking against human labels.

**RAG.** Measure retrieval alone (recall@k, MRR) before the answer (faithfulness, correctness). Look at chunks by hand. Same embedding model and normalisation for index and query. Enforce access rights at retrieval.

**Fine-tuning** comes after prompting and retrieval have been measured. Hold out data that resembles production, and check for lost general ability.

**Serving.** Identical preprocessing, versioned model with data and code, p95 latency and memory at real batch and sequence length, quality checked again after quantisation. Monitor input drift, output distribution and delayed labels. Keep a rollback.

**Reproducibility.** Seed, data hash, configuration, library and hardware versions. Some GPU operations stay nondeterministic; report it.
