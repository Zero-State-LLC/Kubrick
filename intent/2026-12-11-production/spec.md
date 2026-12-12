# Production verification plan

1. Treat defect times as seconds in the source take. A known interval must
   satisfy 0 <= start <= end <= duration. Samples must be inside it. Retain
   the legacy untimed report shape. Treat the old VLM zero pair without
   samples as unknown. An explicit measurement at zero is real.
2. Exercise the same case in the scorer, review JSON, browser seek control
   and trimmed OTIO. Unknown times stay unplaced. Keep coordinate conversion
   in the exporter. Do not re-run a provider to obtain timing.
3. Probe legacy and malformed shot contracts before changing validation.
   Check recovery with interrupted writes, concurrent work, moved projects,
   changed inputs and unresolved previous attempts. Reuse only verified work.
4. Extend the existing review bundle and ledger. Test non-adjacent rechecks,
   estimates, explicit decisions, invalidation and offline operation.
5. Require reproducible installation, upgrade and rollback evidence, the
   existing benchmark criteria and owner release approval. Do not infer
   field performance from synthetic observations.
