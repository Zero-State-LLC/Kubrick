# Blind review for the filmmaker pilot

These are empty collection sheets. Each row represents one lock on a source take.
The 80 IDs reserve space for the minimum sample. Add matching IDs across sheets
if more cases are needed. Leave labels and attestations blank until verified.
Keep completed sheets and project media outside the public repository.

## Prepare the review

1. Copy [the roster](roster.csv) to private storage. Record a stable project and
   take ID, relative media reference, file SHA-256, applicable lock, expected fact,
   time window in seconds, and rights evidence. Confirm clearance before sharing.
   Keep each project and source take in one split. Reserve at least two independent
   projects for holdout. Include visible, occluded, wide, pov, cut and chain views.
2. Copy only the shared case fields into [sheet A](reviewer-a.csv) and
   [sheet B](reviewer-b.csv). Give each reviewer just their sheet and approved
   media. Use neutral file names. Withhold model judgments and the other review.
3. Each reviewer records their name, observable fact and time. Use `clean` for
   a demonstrated match and `critical` for a demonstrated critical violation.
   Mark unclear evidence `unresolved` during intake. Never infer a pass from
   an obscured object.
4. After both sheets are returned, join by ID in [adjudication](adjudication.csv).
   Preserve both answers. Record agreement or explain how a disagreement was
   resolved, who decided, and the evidence used. Keep unresolved cases in the
   intake log. Resolve them before freezing the evaluation roster.

## Freeze before scoring

Use the [operator guide](../LOCAL-FILMMAKER-WORKFLOW.md#freeze-and-score-a-benchmark)
and its example JSON structure. CSV sheets are working records, not CLI inputs.
Build a private manifest with `synthetic` set to false and an immutable
`judge_configuration` identifying the actual model, settings and threshold.
Join the roster and adjudication by unique ID. Use the final label as `label`,
the reviewer identities as `reviewer`, and the decision record as `adjudication`.
Encode `views` as an array. Set `rights_cleared` and `independent_human_label`
to JSON true only with supporting records. Check for duplicate or missing IDs.

Count at least 50 clean and 30 critical holdout cases before freeze. Record the
freeze digest with the predictions. Do not change the roster after seeing scores.
At the minimum counts, at most 5 clean cases may block and at least 27 critical
cases must be detected on the correct lock. For larger sets use the 10% maximum
and 90% minimum rates. Report missing predictions, abstentions, per-project and
per-lock results, small slices and project-cluster uncertainty separately.

## Check completed records offline

Use a separate private directory for completed sheets, source media and
outputs. Never commit the completed sheets. Write the judge configuration
as a JSON object in `judge.json` in that directory. Enter relative paths
in `media_ref`, seconds in the timing fields, and comma- or space-separated
view names. Use true only for verified attestations. Run from the checkout.

```sh
python tools/qualify_pilot.py freeze ../private --out ../private/frozen.json
python scripts/kubrick.py do bundle --action benchmark score --input ../private/frozen.json --predictions ../private/predictions.json --out ../private/score.json
```

The intake tool matches both reviewers to the adjudication, checks file
hashes, rejects duplicate evidence intervals and applies the benchmark
eligibility rules. The freeze contains private information. Keep it with
the original sheets. Validation cannot establish actual ownership or
independence. The responsible person must check those records separately.

## Timed filmmaker tasks

Use [the paired worksheet](usability.csv) for at least three independent
filmmakers. Record anonymized participant IDs, full commit hashes, the
same task set for both builds, and either `baseline-first` or
`candidate-first`. Alternate the order. Record task seconds and missed
seeded defects for each version. Without coaching, ask each participant to
locate the seeded defect, explain the evidence, choose a correction and
reopen the moved bundle. Record true or false for each candidate task and
for independence and unassisted completion.

```sh
python tools/qualify_pilot.py usability ../private --out ../private/usability.json
```

The proposed target is unassisted completion by all participants, a 20%
reduction in median time and no increase in total missed defects. Keep raw
results for inspection. A passing summary cannot authorize a release.
