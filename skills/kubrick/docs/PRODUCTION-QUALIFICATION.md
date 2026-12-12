# Local production qualification

The supported workflow begins with a self-contained brief and ends with
a proposed editorial handoff. Keep the original project, raw media, prior
receipts and editor history together. The workflow never authorizes payment,
publishes a skill or promotes a take.

## Compatibility matrix

| Surface | Expected result | Verification |
|---|---|---|
| Existing CLI and script entry points | Omitted durations keep their default. Explicit nonpositive durations, duplicate IDs and impossible generation joins fail before a usable compile. | `scripts/test_local_workflow.py`, `scripts/test_keyframe_adapter.py` |
| Reused take | A usable trimmed source can be reused without its original generation join. Unresolved generation aliases still block. | `scripts/test_retime_plan.py`, `scripts/test_audit_u9_u11.py` |
| MCP | Same bounded command routes, explicit project root and path validation. Never accept a decision path outside the permitted roots. | `scripts/test_host_profiles.py`, `tests/test_io_contract.py` |
| Pre-review compile receipt | Original consumers stay available. Recompile to create a digest-bound shot review before using the review action. | [Operator workflow](LOCAL-FILMMAKER-WORKFLOW.md) |
| Earlier bound review | Import prior JSON with its media. Recheck decisions when evidence bindings differ. Missing or stale assets cannot establish a match. | `scripts/test_filmmaker_review.py` |
| Legacy untimed defect | Report it without a fabricated marker. Validate source intervals and keep only visible times in the edit. | `scripts/test_full_take_qc.py`, `scripts/test_local_workflow.py` |
| Checkpoint | Verify all source and output bytes before reuse. Changed inputs, tool revisions, incomplete output or unknown attempts require intervention. | `tests/test_checkpoint.py` |
| Cost scenarios | Report estimates for video only. Do not assume missing rates are zero. Reused takes add no generation, shared clips count once. | `scripts/test_spend_plan_numeric_guard.py` |
| Evidence dependencies | A change to a parent reopens affected decisions, including non-adjacent shots. Preserve independent decisions. | `tests/test_review_queue.py`, `scripts/test_revision_evidence.py` |
| Base install | HTML and JSON require no video encoder or timeline library. Use the base Python requirements for planning. | [Agent setup](AGENT-SETUP.md) |
| Optional measurement | FFmpeg and FFprobe for local sampling. OpenTimelineIO for timeline interchange. Read back markers from the serialized file. | `KUBRICK_TEST_MEDIA=1` and [native workflow](https://github.com/Zero-State-LLC/Kubrick/blob/main/.github/workflows/local-workflow.yml) |

## Upgrade and recovery rehearsal

1. Record the exact baseline, candidate, Python and optional tool versions.
   Use a copy of the project. Save content hashes for the brief, source
   media, previous outputs and unrelated project files.
2. Use the [project installer](AGENT-SETUP.md) with a prepared interpreter.
   Compile the authority-transfer example and save its three decisions.
   Expect proceed, review and repair in that order.
3. Update from the candidate checkout. Open the previous receipt with the
   new reader. Recompile into a new directory. Repeat with the same inputs
   and verify checkpoint reuse. Confirm shot IDs, media hashes, issue times
   and decisions. Preserve original receipts and all stale history.
4. Issue `python scripts/install_host.py rollback --project "My Film"`
   from the checkout. Check that the original discovery file points to its
   previous revision. Read the original and upgraded receipt. Compare
   unchanged inputs and unrelated file hashes before resuming normal use.
5. For an incomplete checkpoint, retain the partial directory and choose
   a new output. A process interruption releases the local write lock.
   Independently reconcile an unknown provider attempt before any paid retry.

## What each check can establish

Run [contributor verification](../CONTRIBUTING.md) on a clean checkout.
Archive the exact commit, command log, coverage, and all hosted results.
Exercise the Python 3.10 through 3.14 contract matrix and the Windows,
macOS and Linux installation and project lanes. The platform lanes and
interpreter lanes cover different combinations.

Run `python tools/benchmark_revision.py --shots 100` with FFmpeg. Changing
the first duration must schedule one check for independent shots and 100
for a dependent chain. Both must produce the same frame hashes as a clean
rebuild. Report actual elapsed times separately. A chain can take as long
as a clean run.

Run the recorded hold replay with all 13 takes and then with shot 999.
The incomplete request must fail. Freeze and score the six synthetic
benchmark cases only as a mechanics check. Synthetic results must stay
unvalidated. Inspect the distribution of abstentions and misses.

The offline demo checks default Python network behavior. It cannot certify
an external service, an arbitrary third-party player or a judge model.
The review page supports keyboard selection, local video seeking and
revision-bound decision files. No editor decision grants spend authority.

## Open gates

Keep visual claims advisory pending the [private pilot](pilot/README.md).
Record holdout results by project, view and lock with uncertainty. Keep
failed or incomplete records in the private audit trail. Run the independent
filmmaker tasks separately. Any unqualified automated gate required for
the supported release scope blocks release.

Before tagging, freeze the supported surface, rerun the gates on the exact
candidate, resolve critical defects and document remaining limitations.
Use the [release checklist](RELEASE-CHECKLIST.md) and obtain owner approval
for the final commit. The product and production envelope have independent
versions. No automatic schema bump, catalog submission or deployment follows.
